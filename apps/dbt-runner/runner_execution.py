"""Application service coordinating one isolated dbt execution."""

import json
import logging
from pathlib import Path

from runner_contracts import RunRequest, RunnerExecutionError
from runner_ports import (
    ArtifactPublisher,
    DbtProcessRunner,
    LakeInputStager,
    MaterializationArtifacts,
    RevisionHydrator,
    WorktreeFactory,
)
from runner_validation import (
    dbt_build_command,
    dbt_failure_detail,
    redact_error,
    render_lake_sources,
    render_model_tests,
    validate_materialization_artifacts,
)

logger = logging.getLogger(__name__)


class DbtRunExecutor:
    def __init__(
        self,
        revision_hydrator: RevisionHydrator,
        lake_stager: LakeInputStager,
        process_runner: DbtProcessRunner,
        artifact_publisher: ArtifactPublisher,
        worktree_factory: WorktreeFactory,
        project_renderer=None,
    ) -> None:
        self._revision_hydrator = revision_hydrator
        self._lake_stager = lake_stager
        self._process_runner = process_runner
        self._artifact_publisher = artifact_publisher
        self._worktree_factory = worktree_factory
        self._project_renderer = project_renderer or self._render_project_inputs

    async def execute(self, request: RunRequest) -> dict[str, str]:
        with self._worktree_factory.create() as worktree:
            self._revision_hydrator.hydrate(request, worktree)
            target_database = worktree / "materialized.duckdb"
            lake_tables = self._lake_stager.stage(
                request.workspace_id, target_database, worktree
            )
            profiles, artifacts_directory = self._project_renderer(
                request, worktree, target_database, lake_tables
            )
            command = dbt_build_command(request.model_name) + [
                "--project-dir",
                str(worktree),
                "--profiles-dir",
                str(profiles),
                "--target-path",
                str(artifacts_directory),
            ]
            try:
                process = await self._process_runner.run(command)
            except ValueError as error:
                raise RunnerExecutionError(str(error)) from error
            stdout = process.stdout.decode(errors="replace")
            stderr = process.stderr.decode(errors="replace")
            if process.timed_out:
                raise RunnerExecutionError("dbt model execution timed out")
            if process.returncode:
                detail = dbt_failure_detail(stdout, stderr)
                logger.warning(
                    "dbt build failed for run %s: %s", request.run_id, detail
                )
                raise RunnerExecutionError(detail)

            manifest = artifacts_directory / "manifest.json"
            run_results = artifacts_directory / "run_results.json"
            if not manifest.exists() or not run_results.exists():
                raise RunnerExecutionError("dbt did not produce required artifacts")
            try:
                relation_name = validate_materialization_artifacts(
                    request.model_name,
                    json.loads(manifest.read_text()),
                    json.loads(run_results.read_text()),
                )
            except (OSError, json.JSONDecodeError, ValueError) as error:
                raise RunnerExecutionError(
                    f"dbt artifact validation failed: {error}"
                ) from error

            logs = artifacts_directory / "logs.txt"
            logs.write_text(redact_error(f"stdout:\n{stdout}\nstderr:\n{stderr}"))
            published = self._artifact_publisher.publish(
                MaterializationArtifacts(
                    relation_name=relation_name,
                    target_database=target_database,
                    manifest=manifest,
                    run_results=run_results,
                    logs=logs,
                ),
                request.workspace_id,
                request.run_id,
            )
            return published.to_payload()

    @staticmethod
    def _render_project_inputs(
        request: RunRequest,
        worktree: Path,
        target_database: Path,
        lake_tables: list[str],
    ) -> tuple[Path, Path]:
        models = worktree / "models"
        models.mkdir(exist_ok=True)
        (models / "portia_lake_sources.yml").write_text(
            render_lake_sources(lake_tables)
        )
        (models / "portia_model_tests.yml").write_text(
            render_model_tests(request.model_name, request.test_definitions)
        )
        profiles = worktree / "profiles"
        profiles.mkdir()
        (profiles / "profiles.yml").write_text(
            "portia:\n  target: portia\n  outputs:\n    portia:\n"
            "      type: duckdb\n      path: " + json.dumps(str(target_database)) + "\n"
        )
        return profiles, worktree / "artifacts"
