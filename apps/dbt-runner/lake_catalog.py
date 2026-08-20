"""Lake-catalog path rules owned by the dbt runner storage boundary."""
from pathlib import Path
from uuid import UUID


def workspace_catalog_path(repository_root: Path, workspace_id: UUID) -> Path:
    """Return the local DuckLake catalog path for a workspace UUID."""
    return repository_root / str(workspace_id) / "catalog.duckdb"
