"""Compatibility boundary and production composition for isolated dbt execution."""

import os

from lake_catalog import DuckDbLakeInputStager
from object_storage import (
    S3ArtifactPublisher,
    S3RevisionHydrator,
    configured_s3_client,
)
from run_worktree import TemporaryWorktreeFactory
from runner_contracts import RunRequest, RunnerExecutionError
from runner_execution import DbtRunExecutor
from runner_limits import LimitedDbtProcessRunner

_default_executor: DbtRunExecutor | None = None


def build_dbt_run_executor() -> DbtRunExecutor:
    client = configured_s3_client()
    bucket = os.environ["S3_BUCKET"]
    return DbtRunExecutor(
        revision_hydrator=S3RevisionHydrator(client, bucket),
        lake_stager=DuckDbLakeInputStager(),
        process_runner=LimitedDbtProcessRunner(),
        artifact_publisher=S3ArtifactPublisher(client, bucket),
        worktree_factory=TemporaryWorktreeFactory(),
    )


def default_executor() -> DbtRunExecutor:
    global _default_executor
    if _default_executor is None:
        _default_executor = build_dbt_run_executor()
    return _default_executor


async def execute_dbt_run(request: RunRequest) -> dict[str, str]:
    return await default_executor().execute(request)


__all__ = [
    "RunRequest",
    "RunnerExecutionError",
    "build_dbt_run_executor",
    "execute_dbt_run",
]
