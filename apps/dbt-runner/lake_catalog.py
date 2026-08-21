"""Lake-catalog path rules owned by the dbt runner storage boundary."""
from pathlib import Path
import shutil
from uuid import UUID


def workspace_catalog_path(repository_root: Path, workspace_id: UUID) -> Path:
    """Return the local DuckLake catalog path for a workspace UUID."""
    return repository_root / str(workspace_id) / "catalog.duckdb"


def copy_catalog_snapshot(catalog: Path, worktree: Path) -> Path:
    """Give a read-only dbt run its own DuckLake metadata-file handle."""
    snapshot = worktree / "lake-catalog.duckdb"
    shutil.copy2(catalog, snapshot)
    return snapshot
