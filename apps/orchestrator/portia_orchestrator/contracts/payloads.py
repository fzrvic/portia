"""Typed command, workflow input/output, and outbox envelope contracts.

Pure stdlib only so this module stays safe inside Temporal's workflow sandbox.
"""
from __future__ import annotations

from dataclasses import dataclass
from typing import Any
from uuid import UUID

from .identity import DurableTaskKind
from .queues import DBT_RUNNER_TASK_QUEUE, RUST_TASK_QUEUE
from .status import DispatchStatus

NIL_UUID = UUID("00000000-0000-0000-0000-000000000000")
VALID_RECONCILIATION_OPERATIONS = frozenset({"CREATE", "UPDATE", "DELETE"})


def _parse_uuid(value: Any, label: str, *, forbid_nil: bool = True) -> UUID:
    if isinstance(value, UUID):
        parsed = value
    elif isinstance(value, str):
        try:
            parsed = UUID(value)
        except ValueError as error:
            raise ValueError(f"{label} must be a valid UUID: {error}") from error
    else:
        raise ValueError(f"{label} must be a UUID string")
    if forbid_nil and parsed == NIL_UUID:
        raise ValueError(f"{label} cannot be nil")
    return parsed


def _require_non_empty(value: Any, label: str) -> str:
    if not isinstance(value, str) or not value.strip():
        raise ValueError(f"{label} cannot be empty")
    return value


def _optional_str(value: Any, label: str) -> str | None:
    if value is None:
        return None
    if not isinstance(value, str):
        raise ValueError(f"{label} must be a string or null")
    return value


def _check_metadata_secrets(metadata: Any, *, forbid_key: bool) -> dict[str, Any]:
    if not isinstance(metadata, dict):
        raise ValueError("source_metadata must be a JSON object")
    for key in metadata:
        lower = key.lower()
        if (
            "secret" in lower
            or "token" in lower
            or "password" in lower
            or (forbid_key and "key" in lower and lower not in ("dataset_ref", "source_key"))
        ):
            raise ValueError(f"Credential-bearing field '{key}' forbidden in command payload")
    return dict(metadata)


def _require_non_negative_int(value: Any, label: str) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or value < 0:
        raise ValueError(f"{label} must be a non-negative integer")
    return value


@dataclass(frozen=True)
class LakeRefreshScope:
    """Matches Rust serde external tagging: 'FullWorkspace' or {'Tables': [uuid, ...]}."""

    tables: tuple[UUID, ...] | None = None

    @classmethod
    def full_workspace(cls) -> "LakeRefreshScope":
        return cls(tables=None)

    @classmethod
    def for_tables(cls, table_ids: list[UUID] | tuple[UUID, ...]) -> "LakeRefreshScope":
        return cls(tables=tuple(table_ids))

    @property
    def is_full_workspace(self) -> bool:
        return self.tables is None

    @classmethod
    def from_raw(cls, raw: Any) -> "LakeRefreshScope":
        if raw == "FullWorkspace":
            return cls.full_workspace()
        if isinstance(raw, dict) and set(raw.keys()) == {"Tables"} and isinstance(raw["Tables"], list):
            return cls.for_tables([_parse_uuid(item, "Table ID", forbid_nil=False) for item in raw["Tables"]])
        raise ValueError(f"Invalid LakeRefreshScope value: {raw!r}")

    def to_raw(self) -> str | dict[str, list[str]]:
        if self.tables is None:
            return "FullWorkspace"
        return {"Tables": [str(table_id) for table_id in self.tables]}


@dataclass(frozen=True)
class KaggleRawImportCommand:
    job_id: UUID
    workspace_id: UUID
    dataset_ref: str
    file_name: str
    display_name: str
    description: str | None
    source_metadata: dict[str, Any]
    max_bytes: int

    def __repr__(self) -> str:
        return (
            f"KaggleRawImportCommand(job_id={self.job_id!r}, workspace_id={self.workspace_id!r}, "
            f"dataset_ref={self.dataset_ref!r}, file_name={self.file_name!r}, "
            f"display_name={self.display_name!r}, description={self.description!r}, "
            "source_metadata='[REDACTED/SOURCE_METADATA]', "
            f"max_bytes={self.max_bytes!r})"
        )

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "KaggleRawImportCommand":
        return cls(
            job_id=_parse_uuid(data.get("job_id"), "Job ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            dataset_ref=_require_non_empty(data.get("dataset_ref"), "Dataset ref"),
            file_name=_require_non_empty(data.get("file_name"), "File name"),
            display_name=_require_non_empty(data.get("display_name"), "Display name"),
            description=_optional_str(data.get("description"), "description"),
            source_metadata=_check_metadata_secrets(data.get("source_metadata"), forbid_key=True),
            max_bytes=_require_non_negative_int(data.get("max_bytes"), "max_bytes"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "job_id": str(self.job_id),
            "workspace_id": str(self.workspace_id),
            "dataset_ref": self.dataset_ref,
            "file_name": self.file_name,
            "display_name": self.display_name,
            "description": self.description,
            "source_metadata": dict(self.source_metadata),
            "max_bytes": self.max_bytes,
        }


@dataclass(frozen=True)
class KaggleImportOutput:
    job_id: UUID
    raw_asset_id: UUID
    files_imported: int

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "KaggleImportOutput":
        return cls(
            job_id=_parse_uuid(data.get("job_id"), "Job ID"),
            raw_asset_id=_parse_uuid(data.get("raw_asset_id"), "Raw asset ID"),
            files_imported=_require_non_negative_int(data.get("files_imported"), "files_imported"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "job_id": str(self.job_id),
            "raw_asset_id": str(self.raw_asset_id),
            "files_imported": self.files_imported,
        }


@dataclass(frozen=True)
class GoogleDriveRawImportCommand:
    job_id: UUID
    workspace_id: UUID
    file_id: str
    file_name: str
    display_name: str
    description: str | None
    source_metadata: dict[str, Any]
    max_bytes: int

    def __repr__(self) -> str:
        return (
            f"GoogleDriveRawImportCommand(job_id={self.job_id!r}, workspace_id={self.workspace_id!r}, "
            f"file_id={self.file_id!r}, file_name={self.file_name!r}, "
            f"display_name={self.display_name!r}, description={self.description!r}, "
            "source_metadata='[REDACTED/SOURCE_METADATA]', "
            f"max_bytes={self.max_bytes!r})"
        )

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "GoogleDriveRawImportCommand":
        return cls(
            job_id=_parse_uuid(data.get("job_id"), "Job ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            file_id=_require_non_empty(data.get("file_id"), "File ID"),
            file_name=_require_non_empty(data.get("file_name"), "File name"),
            display_name=_require_non_empty(data.get("display_name"), "Display name"),
            description=_optional_str(data.get("description"), "description"),
            source_metadata=_check_metadata_secrets(data.get("source_metadata"), forbid_key=False),
            max_bytes=_require_non_negative_int(data.get("max_bytes"), "max_bytes"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "job_id": str(self.job_id),
            "workspace_id": str(self.workspace_id),
            "file_id": self.file_id,
            "file_name": self.file_name,
            "display_name": self.display_name,
            "description": self.description,
            "source_metadata": dict(self.source_metadata),
            "max_bytes": self.max_bytes,
        }


@dataclass(frozen=True)
class GoogleDriveImportOutput:
    job_id: UUID
    raw_asset_id: UUID
    files_imported: int

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "GoogleDriveImportOutput":
        return cls(
            job_id=_parse_uuid(data.get("job_id"), "Job ID"),
            raw_asset_id=_parse_uuid(data.get("raw_asset_id"), "Raw asset ID"),
            files_imported=_require_non_negative_int(data.get("files_imported"), "files_imported"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "job_id": str(self.job_id),
            "raw_asset_id": str(self.raw_asset_id),
            "files_imported": self.files_imported,
        }


@dataclass(frozen=True)
class UrlImportIdentity:
    workspace_id: UUID
    job_id: UUID

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "UrlImportIdentity":
        return cls(
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            job_id=_parse_uuid(data.get("job_id"), "Job ID"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "workspace_id": str(self.workspace_id),
            "job_id": str(self.job_id),
        }


@dataclass(frozen=True)
class LakeIngestionCommand:
    job_id: UUID
    workspace_id: UUID
    raw_file_ids: tuple[UUID, ...]
    table_names: dict[str, str]

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "LakeIngestionCommand":
        raw_ids = data.get("raw_file_ids")
        if not isinstance(raw_ids, list) or not raw_ids:
            raise ValueError("Raw file IDs cannot be empty")
        table_names = data.get("table_names")
        if not isinstance(table_names, dict):
            raise ValueError("table_names must be an object")
        normalized_tables = {
            str(_parse_uuid(k, "Table name raw file ID", forbid_nil=False)): str(v)
            for k, v in table_names.items()
        }
        return cls(
            job_id=_parse_uuid(data.get("job_id"), "Job ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            raw_file_ids=tuple(_parse_uuid(item, "Raw file ID", forbid_nil=False) for item in raw_ids),
            table_names=normalized_tables,
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "job_id": str(self.job_id),
            "workspace_id": str(self.workspace_id),
            "raw_file_ids": [str(item) for item in self.raw_file_ids],
            "table_names": dict(self.table_names),
        }


@dataclass(frozen=True)
class LakeIngestionInput:
    job_id: UUID
    workspace_id: UUID
    raw_file_ids: tuple[UUID, ...] | None = None
    table_names: dict[str, str] | None = None

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "LakeIngestionInput":
        raw_ids = data.get("raw_file_ids")
        table_names = data.get("table_names")
        return cls(
            job_id=_parse_uuid(data.get("job_id"), "Job ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            raw_file_ids=(
                None
                if raw_ids is None
                else tuple(_parse_uuid(item, "Raw file ID", forbid_nil=False) for item in raw_ids)
            ),
            table_names=(
                None
                if table_names is None
                else {
                    str(_parse_uuid(k, "Table name raw file ID", forbid_nil=False)): str(v)
                    for k, v in table_names.items()
                }
            ),
        )

    def to_dict(self) -> dict[str, Any]:
        payload: dict[str, Any] = {
            "job_id": str(self.job_id),
            "workspace_id": str(self.workspace_id),
        }
        if self.raw_file_ids is not None:
            payload["raw_file_ids"] = [str(item) for item in self.raw_file_ids]
        if self.table_names is not None:
            payload["table_names"] = dict(self.table_names)
        return payload


@dataclass(frozen=True)
class LakeIngestionOutput:
    job_id: UUID
    workspace_id: UUID
    created_tables: int

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "LakeIngestionOutput":
        return cls(
            job_id=_parse_uuid(data.get("job_id"), "Job ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            created_tables=_require_non_negative_int(data.get("created_tables"), "created_tables"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "job_id": str(self.job_id),
            "workspace_id": str(self.workspace_id),
            "created_tables": self.created_tables,
        }


@dataclass(frozen=True)
class DatasetReconciliationCommand:
    job_id: UUID
    workspace_id: UUID
    dataset_id: UUID
    operation: str
    requested_name: str | None
    requested_description: str | None
    requested_table_ids: tuple[UUID, ...]

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "DatasetReconciliationCommand":
        operation = data.get("operation")
        if not isinstance(operation, str) or operation not in VALID_RECONCILIATION_OPERATIONS:
            raise ValueError(f"Invalid reconciliation operation: '{operation}'")
        requested_name = _optional_str(data.get("requested_name"), "requested_name")
        if operation == "CREATE" and (requested_name is None or not requested_name.strip()):
            raise ValueError("Dataset name is required for CREATE")
        table_ids = data.get("requested_table_ids")
        if not isinstance(table_ids, list):
            raise ValueError("requested_table_ids must be a list")
        return cls(
            job_id=_parse_uuid(data.get("job_id"), "Job ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            dataset_id=_parse_uuid(data.get("dataset_id"), "Dataset ID"),
            operation=operation,
            requested_name=requested_name,
            requested_description=_optional_str(data.get("requested_description"), "requested_description"),
            requested_table_ids=tuple(_parse_uuid(item, "Table ID", forbid_nil=False) for item in table_ids),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "job_id": str(self.job_id),
            "workspace_id": str(self.workspace_id),
            "dataset_id": str(self.dataset_id),
            "operation": self.operation,
            "requested_name": self.requested_name,
            "requested_description": self.requested_description,
            "requested_table_ids": [str(item) for item in self.requested_table_ids],
        }


@dataclass(frozen=True)
class DatasetReconciliationInput:
    job_id: UUID
    workspace_id: UUID
    dataset_id: UUID | None = None
    operation: str | None = None
    requested_name: str | None = None
    requested_description: str | None = None
    requested_table_ids: tuple[UUID, ...] | None = None

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "DatasetReconciliationInput":
        dataset_id = data.get("dataset_id")
        table_ids = data.get("requested_table_ids")
        return cls(
            job_id=_parse_uuid(data.get("job_id"), "Job ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            dataset_id=None if dataset_id is None else _parse_uuid(dataset_id, "Dataset ID"),
            operation=_optional_str(data.get("operation"), "operation"),
            requested_name=_optional_str(data.get("requested_name"), "requested_name"),
            requested_description=_optional_str(data.get("requested_description"), "requested_description"),
            requested_table_ids=(
                None
                if table_ids is None
                else tuple(_parse_uuid(item, "Table ID", forbid_nil=False) for item in table_ids)
            ),
        )

    def to_dict(self) -> dict[str, Any]:
        payload: dict[str, Any] = {
            "job_id": str(self.job_id),
            "workspace_id": str(self.workspace_id),
        }
        if self.dataset_id is not None:
            payload["dataset_id"] = str(self.dataset_id)
        if self.operation is not None:
            payload["operation"] = self.operation
        if self.requested_name is not None or self.dataset_id is not None:
            payload["requested_name"] = self.requested_name
        if self.requested_description is not None or self.dataset_id is not None:
            payload["requested_description"] = self.requested_description
        if self.requested_table_ids is not None:
            payload["requested_table_ids"] = [str(item) for item in self.requested_table_ids]
        return payload


@dataclass(frozen=True)
class DatasetReconciliationOutput:
    job_id: UUID

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "DatasetReconciliationOutput":
        return cls(job_id=_parse_uuid(data.get("job_id"), "Job ID"))

    def to_dict(self) -> dict[str, Any]:
        return {"job_id": str(self.job_id)}


@dataclass(frozen=True)
class QueryExecutionCommand:
    execution_id: UUID
    workspace_id: UUID
    environment_provider: str
    environment_db_path: str
    sql_text: str
    purpose: str

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "QueryExecutionCommand":
        return cls(
            execution_id=_parse_uuid(data.get("execution_id"), "Execution ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            environment_provider=_require_non_empty(
                data.get("environment_provider"), "Environment provider"
            ),
            environment_db_path=_require_non_empty(
                data.get("environment_db_path"), "Environment database path"
            ),
            sql_text=_require_non_empty(data.get("sql_text"), "SQL text"),
            purpose=_require_non_empty(data.get("purpose"), "Purpose"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "execution_id": str(self.execution_id),
            "workspace_id": str(self.workspace_id),
            "environment_provider": self.environment_provider,
            "environment_db_path": self.environment_db_path,
            "sql_text": self.sql_text,
            "purpose": self.purpose,
        }


@dataclass(frozen=True)
class QueryExecutionOutput:
    execution_id: UUID
    columns: tuple[str, ...]
    rows: tuple[Any, ...]
    row_count: int
    execution_time_ms: float
    truncated: bool
    error: str | None

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "QueryExecutionOutput":
        columns = data.get("columns")
        rows = data.get("rows")
        if not isinstance(columns, list) or not isinstance(rows, list):
            raise ValueError("columns and rows must be lists")
        exec_time = data.get("execution_time_ms")
        if isinstance(exec_time, bool) or not isinstance(exec_time, (int, float)):
            raise ValueError("execution_time_ms must be a number")
        truncated = data.get("truncated")
        if not isinstance(truncated, bool):
            raise ValueError("truncated must be a boolean")
        return cls(
            execution_id=_parse_uuid(data.get("execution_id"), "Execution ID"),
            columns=tuple(str(col) for col in columns),
            rows=tuple(rows),
            row_count=_require_non_negative_int(data.get("row_count"), "row_count"),
            execution_time_ms=float(exec_time),
            truncated=truncated,
            error=_optional_str(data.get("error"), "error"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "execution_id": str(self.execution_id),
            "columns": list(self.columns),
            "rows": list(self.rows),
            "row_count": self.row_count,
            "execution_time_ms": self.execution_time_ms,
            "truncated": self.truncated,
            "error": self.error,
        }


@dataclass(frozen=True)
class WorkspaceLakeRefreshCommand:
    job_id: UUID
    workspace_id: UUID
    event_ids: tuple[UUID, ...]
    scope: LakeRefreshScope

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "WorkspaceLakeRefreshCommand":
        event_ids = data.get("event_ids")
        if not isinstance(event_ids, list):
            raise ValueError("event_ids must be a list")
        return cls(
            job_id=_parse_uuid(data.get("job_id"), "Job ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            event_ids=tuple(_parse_uuid(item, "Event ID", forbid_nil=False) for item in event_ids),
            scope=LakeRefreshScope.from_raw(data.get("scope")),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "job_id": str(self.job_id),
            "workspace_id": str(self.workspace_id),
            "event_ids": [str(item) for item in self.event_ids],
            "scope": self.scope.to_raw(),
        }


@dataclass(frozen=True)
class DbtMaterializationCommand:
    run_id: UUID
    workspace_id: UUID
    project_id: UUID
    model_id: UUID
    revision_id: UUID

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "DbtMaterializationCommand":
        return cls(
            run_id=_parse_uuid(data.get("run_id"), "Run ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            project_id=_parse_uuid(data.get("project_id"), "Project ID"),
            model_id=_parse_uuid(data.get("model_id"), "Model ID"),
            revision_id=_parse_uuid(data.get("revision_id"), "Revision ID"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "run_id": str(self.run_id),
            "workspace_id": str(self.workspace_id),
            "project_id": str(self.project_id),
            "model_id": str(self.model_id),
            "revision_id": str(self.revision_id),
        }


@dataclass(frozen=True)
class DbtMaterializationInput:
    run_id: UUID
    workspace_id: UUID | None = None
    project_id: UUID | None = None
    model_id: UUID | None = None
    revision_id: UUID | None = None

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "DbtMaterializationInput":
        return cls(
            run_id=_parse_uuid(data.get("run_id"), "Run ID"),
            workspace_id=None if data.get("workspace_id") is None else _parse_uuid(data["workspace_id"], "Workspace ID"),
            project_id=None if data.get("project_id") is None else _parse_uuid(data["project_id"], "Project ID"),
            model_id=None if data.get("model_id") is None else _parse_uuid(data["model_id"], "Model ID"),
            revision_id=None if data.get("revision_id") is None else _parse_uuid(data["revision_id"], "Revision ID"),
        )

    def to_dict(self) -> dict[str, Any]:
        payload: dict[str, Any] = {"run_id": str(self.run_id)}
        if self.workspace_id is not None:
            payload["workspace_id"] = str(self.workspace_id)
        if self.project_id is not None:
            payload["project_id"] = str(self.project_id)
        if self.model_id is not None:
            payload["model_id"] = str(self.model_id)
        if self.revision_id is not None:
            payload["revision_id"] = str(self.revision_id)
        return payload


@dataclass(frozen=True)
class DbtRunRequest:
    run_id: UUID
    workspace_id: UUID
    project_id: UUID
    revision_id: UUID
    model_id: UUID
    model_name: str
    test_definitions: Any

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "DbtRunRequest":
        return cls(
            run_id=_parse_uuid(data.get("run_id"), "Run ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            project_id=_parse_uuid(data.get("project_id"), "Project ID"),
            revision_id=_parse_uuid(data.get("revision_id"), "Revision ID"),
            model_id=_parse_uuid(data.get("model_id"), "Model ID"),
            model_name=_require_non_empty(data.get("model_name"), "Model name"),
            test_definitions=data.get("test_definitions"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "run_id": str(self.run_id),
            "workspace_id": str(self.workspace_id),
            "project_id": str(self.project_id),
            "revision_id": str(self.revision_id),
            "model_id": str(self.model_id),
            "model_name": self.model_name,
            "test_definitions": self.test_definitions,
        }


@dataclass(frozen=True)
class DbtRunResult:
    relation_name: str
    target_database_path: str
    manifest_key: str
    run_results_key: str
    logs_key: str

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "DbtRunResult":
        return cls(
            relation_name=_require_non_empty(data.get("relation_name"), "relation_name"),
            target_database_path=_require_non_empty(data.get("target_database_path"), "target_database_path"),
            manifest_key=_require_non_empty(data.get("manifest_key"), "manifest_key"),
            run_results_key=_require_non_empty(data.get("run_results_key"), "run_results_key"),
            logs_key=_require_non_empty(data.get("logs_key"), "logs_key"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "relation_name": self.relation_name,
            "target_database_path": self.target_database_path,
            "manifest_key": self.manifest_key,
            "run_results_key": self.run_results_key,
            "logs_key": self.logs_key,
        }


@dataclass(frozen=True)
class DbtMaterializationOutput:
    run_id: UUID

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "DbtMaterializationOutput":
        return cls(run_id=_parse_uuid(data.get("run_id"), "Run ID"))

    def to_dict(self) -> dict[str, Any]:
        return {"run_id": str(self.run_id)}


def _validate_dispatch_route(orchestrator: Any, task_queue: Any) -> tuple[str, str]:
    if not isinstance(orchestrator, str) or orchestrator not in ("rust", "python"):
        raise ValueError(f"Invalid dispatch orchestrator: {orchestrator!r}")
    if not isinstance(task_queue, str) or not task_queue.strip() or task_queue != task_queue.strip():
        raise ValueError(f"Invalid dispatch task_queue: {task_queue!r}")
    if orchestrator == "rust" and task_queue != RUST_TASK_QUEUE:
        raise ValueError(
            f"Rust orchestrator must use task queue '{RUST_TASK_QUEUE}', got '{task_queue}'"
        )
    if orchestrator == "python" and task_queue in (RUST_TASK_QUEUE, DBT_RUNNER_TASK_QUEUE):
        raise ValueError(
            f"Python orchestrator cannot use reserved task queue '{task_queue}'"
        )
    return orchestrator, task_queue


@dataclass(frozen=True)
class WorkflowDispatchEnvelope:
    id: UUID
    task_kind: DurableTaskKind
    task_id: UUID
    workspace_id: UUID
    workflow_id: str
    schema_version: int
    command_payload: dict[str, Any]
    status: DispatchStatus
    attempt: int
    next_attempt_at: str
    leased_until: str | None
    error_message: str | None
    created_at: str
    updated_at: str
    orchestrator: str = "rust"
    task_queue: str = RUST_TASK_QUEUE

    def __post_init__(self) -> None:
        _validate_dispatch_route(self.orchestrator, self.task_queue)

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "WorkflowDispatchEnvelope":
        payload = data.get("command_payload")
        if not isinstance(payload, dict):
            raise ValueError("command_payload must be a JSON object")
        orchestrator = data["orchestrator"] if "orchestrator" in data and data["orchestrator"] is not None else "rust"
        task_queue = data["task_queue"] if "task_queue" in data and data["task_queue"] is not None else RUST_TASK_QUEUE
        orchestrator, task_queue = _validate_dispatch_route(orchestrator, task_queue)
        return cls(
            id=_parse_uuid(data.get("id"), "Envelope ID"),
            task_kind=DurableTaskKind.parse(_require_non_empty(data.get("task_kind"), "task_kind")),
            task_id=_parse_uuid(data.get("task_id"), "Task ID"),
            workspace_id=_parse_uuid(data.get("workspace_id"), "Workspace ID"),
            workflow_id=_require_non_empty(data.get("workflow_id"), "workflow_id"),
            schema_version=_require_non_negative_int(data.get("schema_version"), "schema_version"),
            orchestrator=orchestrator,
            task_queue=task_queue,
            command_payload=dict(payload),
            status=DispatchStatus.parse(_require_non_empty(data.get("status"), "status")),
            attempt=_require_non_negative_int(data.get("attempt"), "attempt"),
            next_attempt_at=_require_non_empty(data.get("next_attempt_at"), "next_attempt_at"),
            leased_until=_optional_str(data.get("leased_until"), "leased_until"),
            error_message=_optional_str(data.get("error_message"), "error_message"),
            created_at=_require_non_empty(data.get("created_at"), "created_at"),
            updated_at=_require_non_empty(data.get("updated_at"), "updated_at"),
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "id": str(self.id),
            "task_kind": self.task_kind.value,
            "task_id": str(self.task_id),
            "workspace_id": str(self.workspace_id),
            "workflow_id": self.workflow_id,
            "orchestrator": self.orchestrator,
            "task_queue": self.task_queue,
            "schema_version": self.schema_version,
            "command_payload": dict(self.command_payload),
            "status": self.status.value,
            "attempt": self.attempt,
            "next_attempt_at": self.next_attempt_at,
            "leased_until": self.leased_until,
            "error_message": self.error_message,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
        }


COMMAND_PARSERS: dict[DurableTaskKind, type] = {
    DurableTaskKind.KAGGLE_RAW_IMPORT: KaggleRawImportCommand,
    DurableTaskKind.GOOGLE_DRIVE_RAW_IMPORT: GoogleDriveRawImportCommand,
    DurableTaskKind.URL_RAW_IMPORT: UrlImportIdentity,
    DurableTaskKind.LAKE_INGESTION: LakeIngestionCommand,
    DurableTaskKind.DATASET_RECONCILIATION: DatasetReconciliationCommand,
    DurableTaskKind.QUERY_EXECUTION: QueryExecutionCommand,
    DurableTaskKind.WORKSPACE_LAKE_REFRESH: WorkspaceLakeRefreshCommand,
    DurableTaskKind.DBT_MATERIALIZATION: DbtMaterializationCommand,
}


def parse_activity_input(kind: DurableTaskKind, raw: Any) -> UUID | Any:
    """Parse untagged activity input (legacy UUID or typed command)."""
    if isinstance(raw, str):
        return _parse_uuid(raw, "Legacy task ID")
    if isinstance(raw, dict):
        if kind == DurableTaskKind.WORKSPACE_LAKE_REFRESH:
            return WorkspaceLakeRefreshCommand.from_dict(raw)
        return COMMAND_PARSERS[kind].from_dict(raw)
    raise ValueError(f"Unsupported activity input for {kind.value}: {type(raw).__name__}")
