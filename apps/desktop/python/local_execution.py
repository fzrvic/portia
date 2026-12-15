"""Local adapters for the existing dbt application service. No Temporal or object store."""
import asyncio
from contextlib import chdir, contextmanager, redirect_stdout, redirect_stderr
import io
import json
import re
from pathlib import Path
import shutil
from uuid import UUID

from runner_contracts import RunRequest
from runner_execution import DbtRunExecutor
from runner_ports import ProcessResult, PublishedArtifacts
from runner_validation import render_lake_sources, render_model_tests, validate_model_name, validate_test_definitions


class RevisionHydrator:
    def __init__(self, revision):
        self.revision = revision

    def hydrate(self, request, worktree):
        models = worktree / "models"
        models.mkdir()
        for model in self.revision["models"]:
            name = validate_model_name(model["name"])
            (models / f"{name}.sql").write_text(model["sql"], encoding="utf-8")
        (worktree / "dbt_project.yml").write_text(
            "name: portia_local\nversion: '1.0'\nconfig-version: 2\nprofile: portia\n"
            "model-paths: [models]\nmodels:\n  portia_local:\n    +materialized: table\n", encoding="utf-8")


class SnapshotStager:
    def __init__(self, snapshot, revision):
        self.snapshot, self.revision = snapshot, revision

    def stage(self, workspace_id, target_database, worktree):
        import duckdb
        shutil.copyfile(self.snapshot, target_database)
        # Seed prior owned outputs for incremental models. Rust remains the only
        # writer to the active database; this connection opens the private copy.
        with duckdb.connect(str(target_database), config={"threads": 2, "memory_limit": "512MB", "enable_external_access": False, "autoinstall_known_extensions": False, "autoload_known_extensions": False}) as connection:
            tables = [row[0] for row in connection.execute(
                "SELECT table_name FROM information_schema.tables WHERE table_schema='main' AND table_type='BASE TABLE'").fetchall()]
            # Source YAML is rendered by dbt/Jinja too; undeclared SQL names can
            # still be queried directly, but template delimiters never enter YAML.
            tables = [name for name in tables if re.fullmatch(r"[A-Za-z0-9_]{1,255}", name)]
            present = connection.execute("SELECT count(*) FROM information_schema.tables WHERE table_schema='_portia_local' AND table_name='dbt_owners'").fetchone()[0]
            connection.execute("CREATE SCHEMA dbt_output")
            if present:
                owned = dict(connection.execute("SELECT model_id,relation_name FROM _portia_local.dbt_owners").fetchall())
                for model in self.revision["models"]:
                    if owned.get(model["id"]) == model["name"]:
                        name = model["name"].replace('"', '""')
                        connection.execute(f'CREATE TABLE dbt_output."{name}" AS SELECT * FROM main."{name}"')
        return tables


class InProcessDbt:
    async def run(self, command):
        if command[:2] != ["dbt", "build"]:
            raise ValueError("Only the controlled dbt build command is supported locally")
        from dbt.cli.main import dbtRunner
        stdout, stderr = io.StringIO(), io.StringIO()
        with redirect_stdout(stdout), redirect_stderr(stderr):
            result = dbtRunner().invoke(command[1:] + ["--no-send-anonymous-usage-stats", "--no-use-colors"])
        if result.exception:
            stderr.write(str(result.exception))
        return ProcessResult(stdout.getvalue().encode(), stderr.getvalue().encode(), 0 if result.success else 1)


class ArtifactPublisher:
    def publish(self, artifacts, workspace_id, run_id):
        return PublishedArtifacts(artifacts.relation_name, str(artifacts.target_database),
            str(artifacts.manifest), str(artifacts.run_results), str(artifacts.logs))


class PersistentWorktree:
    def __init__(self, directory):
        self.directory = directory

    @contextmanager
    def create(self):
        yield self.directory


class ProjectRenderer:
    def __init__(self, revision):
        self.revision = revision

    def __call__(self, request, worktree, target_database, tables):
        models = worktree / "models"
        (models / "portia_sources.yml").write_text(render_lake_sources(tables), encoding="utf-8")
        for model in self.revision["models"]:
            (models / f"{model['name']}_tests.yml").write_text(render_model_tests(model["name"], model["tests"]), encoding="utf-8")
        profiles = worktree / "profiles"
        profiles.mkdir()
        settings = {"enable_external_access": False, "autoinstall_known_extensions": False,
            "autoload_known_extensions": False, "lock_configuration": True, "memory_limit": "512MB"}
        (profiles / "profiles.yml").write_text(
            "portia:\n  target: local\n  outputs:\n    local:\n      type: duckdb\n      schema: dbt_output\n"
            "      threads: 1\n      path: " + json.dumps(target_database.name) + "\n      config_options: " + json.dumps(settings) + "\n", encoding="utf-8")
        return profiles, worktree / "artifacts"


def execute(payload):
    directory = Path(payload["directory"]).resolve(strict=True)
    snapshot = Path(payload["snapshot"]).resolve(strict=True)
    if snapshot.parent != directory or snapshot.name != "snapshot.duckdb":
        raise ValueError("Local dbt requires a private workspace snapshot")
    revision = payload["revision"]
    models = revision["models"]
    if not isinstance(models, list) or not 1 <= len(models) <= 100:
        raise ValueError("Invalid local project revision")
    for model in models:
        validate_model_name(model["name"])
        validate_test_definitions(model["tests"])
    target = next(model for model in models if model["id"] == payload["model_id"])
    request = RunRequest(UUID(payload["run_id"]), UUID(payload["workspace_id"]),
        UUID(revision["project_id"]), UUID(revision["id"]), UUID(target["id"]), target["name"], target["tests"])
    executor = DbtRunExecutor(RevisionHydrator(revision), SnapshotStager(snapshot, revision),
        InProcessDbt(), ArtifactPublisher(), PersistentWorktree(directory), ProjectRenderer(revision))
    # dbt-duckdb parses profile paths as URLs. A private relative filename
    # avoids interpreting the Windows extended-length path prefix as a query.
    with chdir(directory):
        return asyncio.run(executor.execute(request))
