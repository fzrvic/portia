"""Durable task identity and workflow ID mapping matching Rust task_identity.rs."""
from __future__ import annotations

from dataclasses import dataclass
from enum import Enum
from uuid import UUID


class DurableTaskKind(str, Enum):
    KAGGLE_RAW_IMPORT = "kaggle_raw_import"
    GOOGLE_DRIVE_RAW_IMPORT = "google_drive_raw_import"
    URL_RAW_IMPORT = "url_raw_import"
    LAKE_INGESTION = "lake_ingestion"
    DATASET_RECONCILIATION = "dataset_reconciliation"
    QUERY_EXECUTION = "query_execution"
    WORKSPACE_LAKE_REFRESH = "workspace_lake_refresh"
    DBT_MATERIALIZATION = "dbt_materialization"

    @property
    def workflow_prefix(self) -> str:
        return _WORKFLOW_PREFIXES[self]

    @property
    def legacy_mcp_prefix(self) -> str | None:
        return _LEGACY_MCP_PREFIXES[self]

    def format_workflow_id(self, task_id: UUID | str) -> str:
        parsed = task_id if isinstance(task_id, UUID) else UUID(task_id)
        return f"{self.workflow_prefix}{parsed}"

    @classmethod
    def parse(cls, raw: str) -> "DurableTaskKind":
        normalized = raw.strip().lower()
        if normalized in _KIND_ALIASES:
            return _KIND_ALIASES[normalized]
        raise ValueError(f"Unknown durable task kind: '{raw}'")

    @classmethod
    def parse_workflow_id(cls, workflow_id: str) -> tuple["DurableTaskKind", UUID]:
        for kind, prefix in _WORKFLOW_PREFIXES.items():
            if workflow_id.startswith(prefix):
                suffix = workflow_id[len(prefix) :]
                try:
                    task_id = UUID(suffix)
                except ValueError as error:
                    raise ValueError(
                        f"Invalid UUID suffix in workflow ID '{workflow_id}': {error}"
                    ) from error
                if str(task_id) != suffix.lower():
                    raise ValueError(
                        f"Invalid UUID suffix in workflow ID '{workflow_id}': non-canonical format"
                    )
                return kind, task_id
        raise ValueError(f"Unknown or unsupported workflow prefix in: '{workflow_id}'")


_WORKFLOW_PREFIXES: dict[DurableTaskKind, str] = {
    DurableTaskKind.KAGGLE_RAW_IMPORT: "kaggle-import-",
    DurableTaskKind.GOOGLE_DRIVE_RAW_IMPORT: "google-drive-import-",
    DurableTaskKind.URL_RAW_IMPORT: "url-import-",
    DurableTaskKind.LAKE_INGESTION: "lake-import-",
    DurableTaskKind.DATASET_RECONCILIATION: "dataset-reconciliation-",
    DurableTaskKind.QUERY_EXECUTION: "query-execution-",
    DurableTaskKind.WORKSPACE_LAKE_REFRESH: "workspace-lake-refresh-",
    DurableTaskKind.DBT_MATERIALIZATION: "dbt-materialization-",
}

_LEGACY_MCP_PREFIXES: dict[DurableTaskKind, str | None] = {
    DurableTaskKind.KAGGLE_RAW_IMPORT: "kaggle-",
    DurableTaskKind.GOOGLE_DRIVE_RAW_IMPORT: "google-drive-",
    DurableTaskKind.URL_RAW_IMPORT: None,
    DurableTaskKind.LAKE_INGESTION: "lake-import-",
    DurableTaskKind.DATASET_RECONCILIATION: "dataset-",
    DurableTaskKind.QUERY_EXECUTION: "query-execution-",
    DurableTaskKind.WORKSPACE_LAKE_REFRESH: None,
    DurableTaskKind.DBT_MATERIALIZATION: "dbt-materialization-",
}

_KIND_ALIASES: dict[str, DurableTaskKind] = {
    "kaggle_raw_import": DurableTaskKind.KAGGLE_RAW_IMPORT,
    "kaggle_import": DurableTaskKind.KAGGLE_RAW_IMPORT,
    "kaggle": DurableTaskKind.KAGGLE_RAW_IMPORT,
    "google_drive_raw_import": DurableTaskKind.GOOGLE_DRIVE_RAW_IMPORT,
    "google_drive_import": DurableTaskKind.GOOGLE_DRIVE_RAW_IMPORT,
    "google_drive": DurableTaskKind.GOOGLE_DRIVE_RAW_IMPORT,
    "google-drive": DurableTaskKind.GOOGLE_DRIVE_RAW_IMPORT,
    "url_raw_import": DurableTaskKind.URL_RAW_IMPORT,
    "lake_ingestion": DurableTaskKind.LAKE_INGESTION,
    "lake_import": DurableTaskKind.LAKE_INGESTION,
    "lake": DurableTaskKind.LAKE_INGESTION,
    "dataset_reconciliation": DurableTaskKind.DATASET_RECONCILIATION,
    "dataset": DurableTaskKind.DATASET_RECONCILIATION,
    "query_execution": DurableTaskKind.QUERY_EXECUTION,
    "query": DurableTaskKind.QUERY_EXECUTION,
    "workspace_lake_refresh": DurableTaskKind.WORKSPACE_LAKE_REFRESH,
    "lake_refresh": DurableTaskKind.WORKSPACE_LAKE_REFRESH,
    "dbt_materialization": DurableTaskKind.DBT_MATERIALIZATION,
    "dbt": DurableTaskKind.DBT_MATERIALIZATION,
}


@dataclass(frozen=True)
class DurableTaskId:
    kind: DurableTaskKind
    workspace_id: UUID
    task_id: UUID

    @property
    def workflow_id(self) -> str:
        return self.kind.format_workflow_id(self.task_id)

    @classmethod
    def parse_workflow_id(cls, workflow_id: str, workspace_id: UUID) -> "DurableTaskId":
        kind, task_id = DurableTaskKind.parse_workflow_id(workflow_id)
        return cls(kind=kind, workspace_id=workspace_id, task_id=task_id)

    def __str__(self) -> str:
        return f"{self.kind.value}:{self.workspace_id}:{self.task_id}"
