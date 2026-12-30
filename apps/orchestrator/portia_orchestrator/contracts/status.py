"""Lifecycle status enums matching Rust status.rs and workflow_execution.rs."""
from __future__ import annotations

from enum import Enum


class TaskStatus(str, Enum):
    QUEUED = "QUEUED"
    RUNNING = "RUNNING"
    COMPLETED = "COMPLETED"
    FAILED = "FAILED"
    CANCELLED = "CANCELLED"

    @property
    def is_active(self) -> bool:
        return self in (TaskStatus.QUEUED, TaskStatus.RUNNING)

    @property
    def is_terminal(self) -> bool:
        return self in (TaskStatus.COMPLETED, TaskStatus.FAILED, TaskStatus.CANCELLED)

    def can_transition_to(self, target: "TaskStatus") -> bool:
        if self.is_terminal:
            return False
        if self == TaskStatus.QUEUED:
            return target in (TaskStatus.RUNNING, TaskStatus.FAILED, TaskStatus.CANCELLED)
        if self == TaskStatus.RUNNING:
            return target in (TaskStatus.COMPLETED, TaskStatus.FAILED, TaskStatus.CANCELLED)
        return False

    @classmethod
    def parse(cls, raw: str) -> "TaskStatus":
        normalized = raw.strip().upper()
        try:
            return cls(normalized)
        except ValueError as error:
            raise ValueError(f"Unknown task status: '{raw}'") from error


class DispatchStatus(str, Enum):
    PENDING = "PENDING"
    LEASED = "LEASED"
    ACKNOWLEDGED = "ACKNOWLEDGED"
    FAILED = "FAILED"

    @property
    def can_lease(self) -> bool:
        return self in (DispatchStatus.PENDING, DispatchStatus.LEASED)

    @property
    def is_terminal(self) -> bool:
        return self in (DispatchStatus.ACKNOWLEDGED, DispatchStatus.FAILED)

    @classmethod
    def parse(cls, raw: str) -> "DispatchStatus":
        normalized = raw.strip().upper()
        try:
            return cls(normalized)
        except ValueError as error:
            raise ValueError(f"Unknown dispatch status: '{raw}'") from error


class WorkflowExecutionStatus(str, Enum):
    RUNNING = "RUNNING"
    COMPLETED = "COMPLETED"
    FAILED = "FAILED"
    CANCELLED = "CANCELLED"
    TERMINATED = "TERMINATED"
    TIMED_OUT = "TIMED_OUT"
    NOT_FOUND = "NOT_FOUND"

    @property
    def is_terminal(self) -> bool:
        return self in (
            WorkflowExecutionStatus.COMPLETED,
            WorkflowExecutionStatus.FAILED,
            WorkflowExecutionStatus.CANCELLED,
            WorkflowExecutionStatus.TERMINATED,
            WorkflowExecutionStatus.TIMED_OUT,
            WorkflowExecutionStatus.NOT_FOUND,
        )

    @classmethod
    def parse(cls, raw: str) -> "WorkflowExecutionStatus":
        normalized = raw.strip().upper()
        try:
            return cls(normalized)
        except ValueError as error:
            raise ValueError(f"Unknown workflow execution status: '{raw}'") from error
