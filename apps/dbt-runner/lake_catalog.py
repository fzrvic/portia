"""Lake-catalog paths and DuckDB staging owned by the runner boundary."""

import os
import shutil
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any
from uuid import UUID

from runner_contracts import RunnerExecutionError


def workspace_catalog_path(repository_root: Path, workspace_id: UUID) -> Path:
    """Return the local DuckLake catalog path for a workspace UUID."""
    return repository_root / str(workspace_id) / "catalog.duckdb"


def copy_catalog_snapshot(catalog: Path, worktree: Path) -> Path:
    """Give a read-only dbt run its own DuckLake metadata-file handle."""
    snapshot = worktree / "lake-catalog.duckdb"
    shutil.copy2(catalog, snapshot)
    return snapshot


def quote_identifier(identifier: str) -> str:
    return '"' + identifier.replace('"', '""') + '"'


class DuckDbLakeInputStager:
    def __init__(
        self,
        repository_root: Path = Path("/app/data/env_storage/repository/lake"),
        environment: Mapping[str, str] = os.environ,
        connect: Callable[[str], Any] | None = None,
        snapshot: Callable[[Path, Path], Path] = copy_catalog_snapshot,
    ) -> None:
        self._repository_root = repository_root
        self._environment = environment
        self._connect = connect
        self._snapshot = snapshot

    def stage(
        self, workspace_id: UUID, target_database: Path, worktree: Path
    ) -> list[str]:
        catalog = workspace_catalog_path(self._repository_root, workspace_id)
        if not catalog.exists():
            raise RunnerExecutionError(
                "workspace DuckLake catalog is not available to the runner"
            )
        catalog_snapshot = self._snapshot(catalog, worktree)
        connect = self._connect
        if connect is None:
            import duckdb

            connect = duckdb.connect
        connection = connect(str(target_database))
        try:
            endpoint_url = self._environment["S3_ENDPOINT"]
            endpoint = endpoint_url.removeprefix("http://").removeprefix("https://")
            access_key = self._environment["S3_ACCESS_KEY_ID"].replace("'", "''")
            secret_key = self._environment["S3_SECRET_ACCESS_KEY"].replace("'", "''")
            connection.execute("LOAD httpfs; LOAD ducklake")
            connection.execute(
                f"SET s3_endpoint = '{endpoint.replace(chr(39), chr(39) * 2)}';"
            )
            connection.execute("SET s3_url_style = 'path'")
            connection.execute(f"SET s3_access_key_id = '{access_key}';")
            connection.execute(f"SET s3_secret_access_key = '{secret_key}';")
            if endpoint_url.startswith("http://"):
                connection.execute("SET s3_use_ssl = false")
            data_path = (
                f"s3://{self._environment['S3_BUCKET']}/lake/{workspace_id}/data"
            )
            connection.execute(
                f"ATTACH 'ducklake:{catalog_snapshot}' AS lake "
                f"(DATA_PATH '{data_path}', READ_ONLY)"
            )
            rows = connection.execute(
                "SELECT table_name FROM duckdb_tables() "
                "WHERE database_name='lake' AND schema_name='main'"
            ).fetchall()
            for (table_name,) in rows:
                quoted = quote_identifier(table_name)
                connection.execute(
                    f"CREATE TABLE {quoted} AS SELECT * FROM lake.main.{quoted}"
                )
            return [table_name for (table_name,) in rows]
        finally:
            connection.close()
