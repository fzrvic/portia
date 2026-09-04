"""Stable execution values shared across the dbt runner boundary."""

from dataclasses import dataclass
from uuid import UUID

from runner_validation import validate_model_name, validate_test_definitions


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
            return cls(
                run_id=UUID(str(payload["run_id"])),
                workspace_id=UUID(str(payload["workspace_id"])),
                project_id=UUID(str(payload["project_id"])),
                revision_id=UUID(str(payload["revision_id"])),
                model_id=UUID(str(payload["model_id"])),
                model_name=validate_model_name(payload["model_name"]),
                test_definitions=validate_test_definitions(
                    payload.get("test_definitions", [])
                ),
            )
        except (KeyError, TypeError, ValueError) as error:
            raise RunnerExecutionError(f"invalid dbt run request: {error}") from error
