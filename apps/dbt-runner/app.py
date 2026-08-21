"""Isolated dbt execution used by the Python Temporal activity worker."""
import asyncio
import os
import tempfile
import shutil
import subprocess
import json
import logging
from pathlib import Path
from uuid import UUID
from dataclasses import dataclass

import boto3
import duckdb

from runner_validation import (
    dbt_build_command,
    dbt_failure_detail,
    redact_error,
    render_lake_sources,
    render_model_tests,
    validate_model_name,
    validate_test_definitions,
    validate_materialization_artifacts,
)
from project_layout import enforce_project_layout
from platform_packages import hydrate_platform_packages
from lake_catalog import copy_catalog_snapshot, workspace_catalog_path
from runner_limits import configured_memory_limit_bytes, configured_timeout_seconds, run_limited_process

logger = logging.getLogger(__name__)

class RunnerExecutionError(Exception):
    """A safe, user-visible dbt execution failure returned to Temporal."""


@dataclass(frozen=True)
class RunRequest:
    run_id: UUID
    workspace_id: UUID
    project_id: UUID
    revision_id: UUID
    model_id: UUID
    model_name: str
    test_definitions: list[dict]

    @classmethod
    def from_payload(cls, payload: dict) -> "RunRequest":
        try:
            request = cls(
                run_id=UUID(str(payload["run_id"])),
                workspace_id=UUID(str(payload["workspace_id"])),
                project_id=UUID(str(payload["project_id"])),
                revision_id=UUID(str(payload["revision_id"])),
                model_id=UUID(str(payload["model_id"])),
                model_name=validate_model_name(payload["model_name"]),
                test_definitions=validate_test_definitions(payload.get("test_definitions", [])),
            )
        except (KeyError, TypeError, ValueError) as error:
            raise RunnerExecutionError(f"invalid dbt run request: {error}") from error
        return request

def _s3_client():
    return boto3.client(
        "s3",
        endpoint_url=os.environ["S3_ENDPOINT"],
        region_name=os.environ.get("S3_REGION", "us-east-1"),
        aws_access_key_id=os.environ["S3_ACCESS_KEY_ID"],
        aws_secret_access_key=os.environ["S3_SECRET_ACCESS_KEY"],
    )

def _hydrate_revision(request: RunRequest, directory: Path) -> None:
    prefix = f"dbt/projects/{request.workspace_id}/{request.project_id}/revisions/{request.revision_id}/"
    client, bucket = _s3_client(), os.environ["S3_BUCKET"]
    objects = client.list_objects_v2(Bucket=bucket, Prefix=prefix).get("Contents", [])
    if not objects:
        raise RunnerExecutionError("dbt project revision was not found in object storage")
    for item in objects:
        key = item["Key"]
        relative = key.removeprefix(prefix)
        if not relative or relative.startswith("/") or ".." in Path(relative).parts:
            raise RunnerExecutionError("unsafe object key in dbt project revision")
        target = directory / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        client.download_file(bucket, key, str(target))
    enforce_project_layout(directory)
    try:
        # dbt validates the installed vendor tree against packages.yml before it
        # parses models. The platform, rather than user revisions, owns both.
        hydrate_platform_packages(Path("/app/platform_packages"), directory)
    except FileNotFoundError as error:
        raise RunnerExecutionError(str(error)) from error
    (directory / "dbt_project.yml").write_text(
        f"name: learnsql_{str(request.project_id).replace('-', '')}\n"
        "version: '1.0'\n"
        "profile: learnsql\n"
        "model-paths: ['models']\n"
        "models:\n"
        "  +materialized: table\n"
    )

def _quote(identifier: str) -> str:
    return '"' + identifier.replace('"', '""') + '"'

def _stage_lake_inputs(workspace_id: UUID, target: Path) -> list[str]:
    catalog = workspace_catalog_path(
        Path("/app/data/env_storage/repository/lake"), workspace_id
    )
    if not catalog.exists():
        raise RunnerExecutionError("workspace DuckLake catalog is not available to the runner")
    # Environment refreshes can attach the live catalog while a dbt run stages
    # upstream inputs. Use an immutable per-run metadata snapshot so DuckDB's
    # shared-volume file lock cannot reject the read-only attachment.
    catalog_snapshot = copy_catalog_snapshot(catalog, target.parent)
    connection = duckdb.connect(str(target))
    try:
        endpoint = os.environ["S3_ENDPOINT"].removeprefix("http://").removeprefix("https://")
        connection.execute("LOAD httpfs; LOAD ducklake")
        connection.execute(f"SET s3_endpoint = '{endpoint.replace("'", "''")}';")
        connection.execute("SET s3_url_style = 'path'")
        connection.execute(f"SET s3_access_key_id = '{os.environ['S3_ACCESS_KEY_ID'].replace("'", "''")}';")
        connection.execute(f"SET s3_secret_access_key = '{os.environ['S3_SECRET_ACCESS_KEY'].replace("'", "''")}';")
        if os.environ["S3_ENDPOINT"].startswith("http://"):
            connection.execute("SET s3_use_ssl = false")
        data = f"s3://{os.environ['S3_BUCKET']}/lake/{workspace_id}/data"
        connection.execute(
            f"ATTACH 'ducklake:{catalog_snapshot}' AS lake (DATA_PATH '{data}', READ_ONLY)"
        )
        tables = connection.execute("SELECT table_name FROM duckdb_tables() WHERE database_name='lake' AND schema_name='main'").fetchall()
        for (table_name,) in tables:
            quoted = _quote(table_name)
            connection.execute(f"CREATE TABLE {quoted} AS SELECT * FROM lake.main.{quoted}")
        return [table_name for (table_name,) in tables]
    finally:
        connection.close()

def _upload_file(path: Path, key: str) -> None:
    _s3_client().upload_file(str(path), os.environ["S3_BUCKET"], key)

async def _run_dbt(command: list[str]) -> tuple[str, str, int]:
    try:
        memory_limit = configured_memory_limit_bytes()
        timeout_seconds = configured_timeout_seconds()
    except ValueError as error:
        raise RunnerExecutionError(str(error)) from error
    try:
        stdout, stderr, returncode, timed_out = await run_limited_process(command, timeout_seconds, memory_limit)
    except asyncio.CancelledError:
        raise
    if timed_out:
        raise RunnerExecutionError("dbt model execution timed out")
    return stdout.decode(errors="replace"), stderr.decode(errors="replace"), returncode

async def execute_dbt_run(request: RunRequest) -> dict:
    # Stage 3 supplies S3 hydration, a staged DuckDB input catalog, and artifact
    # upload. Until all three are present, fail closed rather than reporting a
    # temporary local database as a durable materialization result.
    with tempfile.TemporaryDirectory(prefix="learnsql-dbt-") as worktree:
        worktree_path = Path(worktree)
        _hydrate_revision(request, worktree_path)
        target = worktree_path / "materialized.duckdb"
        lake_tables = _stage_lake_inputs(request.workspace_id, target)
        sources_directory = worktree_path / "models"
        sources_directory.mkdir(exist_ok=True)
        (sources_directory / "learnsql_lake_sources.yml").write_text(
            render_lake_sources(lake_tables)
        )
        (sources_directory / "learnsql_model_tests.yml").write_text(
            render_model_tests(request.model_name, request.test_definitions)
        )
        profiles = worktree_path / "profiles"
        profiles.mkdir()
        (profiles / "profiles.yml").write_text(
            "learnsql:\n  target: learnsql\n  outputs:\n    learnsql:\n      type: duckdb\n      path: " + str(target) + "\n"
        )
        artifacts = worktree_path / "artifacts"
        stdout, stderr, returncode = await _run_dbt(
            dbt_build_command(request.model_name)
            + ["--project-dir", str(worktree_path), "--profiles-dir", str(profiles), "--target-path", str(artifacts)]
        )
        if returncode:
            detail = dbt_failure_detail(stdout, stderr)
            logger.warning("dbt build failed for run %s: %s", request.run_id, detail)
            raise RunnerExecutionError(detail)
        prefix = f"dbt/runs/{request.workspace_id}/{request.run_id}"
        manifest, run_results = artifacts / "manifest.json", artifacts / "run_results.json"
        if not manifest.exists() or not run_results.exists():
            raise RunnerExecutionError("dbt did not produce required artifacts")
        try:
            relation_name = validate_materialization_artifacts(
                request.model_name,
                json.loads(manifest.read_text()),
                json.loads(run_results.read_text()),
            )
        except (OSError, json.JSONDecodeError, ValueError) as error:
            raise RunnerExecutionError(f"dbt artifact validation failed: {error}") from error
        log_file = artifacts / "logs.txt"
        log_file.write_text(redact_error(f"stdout:\n{stdout}\nstderr:\n{stderr}"))
        output_key, manifest_key, run_results_key, logs_key = f"{prefix}/materialized.duckdb", f"{prefix}/manifest.json", f"{prefix}/run_results.json", f"{prefix}/logs.txt"
        _upload_file(target, output_key)
        _upload_file(manifest, manifest_key)
        _upload_file(run_results, run_results_key)
        _upload_file(log_file, logs_key)
        return {"relation_name": relation_name, "target_database_path": output_key, "manifest_key": manifest_key, "run_results_key": run_results_key, "logs_key": logs_key}
