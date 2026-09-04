"""S3-backed revision hydration and materialization artifact publication."""

import os
from collections.abc import Mapping
from pathlib import Path
from typing import Any
from uuid import UUID

import boto3

from platform_packages import hydrate_platform_packages
from project_layout import enforce_project_layout
from runner_contracts import RunRequest, RunnerExecutionError
from runner_ports import MaterializationArtifacts, PublishedArtifacts


def configured_s3_client(environment: Mapping[str, str] = os.environ):
    return boto3.client(
        "s3",
        endpoint_url=environment["S3_ENDPOINT"],
        region_name=environment.get("S3_REGION", "us-east-1"),
        aws_access_key_id=environment["S3_ACCESS_KEY_ID"],
        aws_secret_access_key=environment["S3_SECRET_ACCESS_KEY"],
    )


class S3RevisionHydrator:
    def __init__(
        self,
        client: Any,
        bucket: str,
        platform_packages_root: Path = Path("/app/platform_packages"),
    ) -> None:
        self._client = client
        self._bucket = bucket
        self._platform_packages_root = platform_packages_root

    def hydrate(self, request: RunRequest, worktree: Path) -> None:
        prefix = (
            f"dbt/projects/{request.workspace_id}/{request.project_id}/"
            f"revisions/{request.revision_id}/"
        )
        objects = self._client.list_objects_v2(
            Bucket=self._bucket, Prefix=prefix
        ).get("Contents", [])
        if not objects:
            raise RunnerExecutionError(
                "dbt project revision was not found in object storage"
            )
        for item in objects:
            key = item["Key"]
            relative = key.removeprefix(prefix)
            if not relative or relative.startswith("/") or ".." in Path(relative).parts:
                raise RunnerExecutionError("unsafe object key in dbt project revision")
            target = worktree / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            self._client.download_file(self._bucket, key, str(target))

        enforce_project_layout(worktree)
        try:
            hydrate_platform_packages(self._platform_packages_root, worktree)
        except FileNotFoundError as error:
            raise RunnerExecutionError(str(error)) from error
        (worktree / "dbt_project.yml").write_text(
            f"name: learnsql_{str(request.project_id).replace('-', '')}\n"
            "version: '1.0'\n"
            "profile: learnsql\n"
            "model-paths: ['models']\n"
            "models:\n"
            "  +materialized: table\n"
        )


class S3ArtifactPublisher:
    def __init__(self, client: Any, bucket: str) -> None:
        self._client = client
        self._bucket = bucket

    def publish(
        self,
        artifacts: MaterializationArtifacts,
        workspace_id: UUID,
        run_id: UUID,
    ) -> PublishedArtifacts:
        prefix = f"dbt/runs/{workspace_id}/{run_id}"
        target_key = f"{prefix}/materialized.duckdb"
        manifest_key = f"{prefix}/manifest.json"
        run_results_key = f"{prefix}/run_results.json"
        logs_key = f"{prefix}/logs.txt"
        for path, key in (
            (artifacts.target_database, target_key),
            (artifacts.manifest, manifest_key),
            (artifacts.run_results, run_results_key),
            (artifacts.logs, logs_key),
        ):
            self._client.upload_file(str(path), self._bucket, key)
        return PublishedArtifacts(
            relation_name=artifacts.relation_name,
            target_database_path=target_key,
            manifest_key=manifest_key,
            run_results_key=run_results_key,
            logs_key=logs_key,
        )
