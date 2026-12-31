"""Runtime configuration for the isolated Portia Python orchestrator worker."""
from __future__ import annotations

import os
import socket
from collections.abc import Mapping
from dataclasses import dataclass, field

from .contracts.queues import (
    FORBIDDEN_ORCHESTRATOR_QUEUES,
    PYTHON_TASK_QUEUE,
    TEMPORAL_NAMESPACE,
)

VALID_LOG_LEVELS = frozenset({"DEBUG", "INFO", "WARNING", "ERROR", "CRITICAL"})


def normalize_temporal_address(raw: str) -> str:
    value = raw.strip()
    if value.startswith("http://"):
        value = value[len("http://") :]
    elif value.startswith("https://"):
        value = value[len("https://") :]
    return value.rstrip("/")


def default_worker_identity() -> str:
    return f"portia-orchestrator@{socket.gethostname()}:{os.getpid()}"


@dataclass(frozen=True)
class OrchestratorConfig:
    temporal_address: str = "localhost:7233"
    temporal_namespace: str = TEMPORAL_NAMESPACE
    task_queue: str = PYTHON_TASK_QUEUE
    worker_identity: str = ""
    health_host: str = "0.0.0.0"
    health_port: int = 9101
    log_level: str = "INFO"
    max_concurrent_activities: int = 10
    max_concurrent_workflow_tasks: int = 10
    graceful_shutdown_timeout_seconds: float = 15.0
    connect_retry_interval_seconds: float = 2.0
    dispatch_database_url: str = field(default="", repr=False)
    dispatch_poll_seconds: float = 0.25
    rust_execution_url: str = "http://127.0.0.1:4001"
    rust_execution_token: str = field(default="", repr=False)

    def __post_init__(self) -> None:
        normalized_address = normalize_temporal_address(self.temporal_address)
        if not normalized_address:
            raise ValueError("temporal_address cannot be empty")
        object.__setattr__(self, "temporal_address", normalized_address)

        namespace = self.temporal_namespace.strip()
        if not namespace:
            raise ValueError("temporal_namespace cannot be empty")
        object.__setattr__(self, "temporal_namespace", namespace)

        queue = self.task_queue.strip()
        if not queue:
            raise ValueError("task_queue cannot be empty")
        if queue in FORBIDDEN_ORCHESTRATOR_QUEUES:
            raise ValueError(
                f"Python orchestrator must not poll isolated queue '{queue}'; "
                f"use '{PYTHON_TASK_QUEUE}' or another dedicated Python queue"
            )
        object.__setattr__(self, "task_queue", queue)

        identity = self.worker_identity.strip() or default_worker_identity()
        object.__setattr__(self, "worker_identity", identity)

        if not (0 <= self.health_port <= 65535):
            raise ValueError(f"health_port must be between 0 and 65535, got {self.health_port}")

        log_level = self.log_level.strip().upper()
        if log_level not in VALID_LOG_LEVELS:
            raise ValueError(f"Unsupported log level: '{self.log_level}'")
        object.__setattr__(self, "log_level", log_level)

        if self.max_concurrent_activities < 1:
            raise ValueError("max_concurrent_activities must be at least 1")
        if self.max_concurrent_workflow_tasks < 1:
            raise ValueError("max_concurrent_workflow_tasks must be at least 1")
        if self.graceful_shutdown_timeout_seconds <= 0:
            raise ValueError("graceful_shutdown_timeout_seconds must be positive")
        if not self.dispatch_poll_seconds > 0:
            raise ValueError("dispatch_poll_seconds must be positive")
        if self.connect_retry_interval_seconds <= 0:
            raise ValueError("connect_retry_interval_seconds must be positive")

    @classmethod
    def from_env(cls, env: Mapping[str, str] | None = None) -> "OrchestratorConfig":
        source = os.environ if env is None else env
        return cls(
            dispatch_database_url=source.get("DATABASE_URL", ""),
            dispatch_poll_seconds=int(source.get("WORKFLOW_DISPATCH_POLL_INTERVAL_MS", "250")) / 1000,
            rust_execution_url=source.get("RUST_EXECUTION_URL", "http://127.0.0.1:4001"),
            rust_execution_token=source.get("RUST_EXECUTION_TOKEN", ""),
            temporal_address=source.get("TEMPORAL_ADDRESS", "localhost:7233"),
            temporal_namespace=source.get("TEMPORAL_NAMESPACE", TEMPORAL_NAMESPACE),
            task_queue=source.get("TEMPORAL_TASK_QUEUE", PYTHON_TASK_QUEUE),
            worker_identity=source.get("ORCHESTRATOR_WORKER_IDENTITY", ""),
            health_host=source.get("ORCHESTRATOR_HEALTH_HOST", "0.0.0.0"),
            health_port=int(source.get("ORCHESTRATOR_HEALTH_PORT", "9101")),
            log_level=source.get("LOG_LEVEL", "INFO"),
            max_concurrent_activities=int(source.get("MAX_CONCURRENT_ACTIVITIES", "10")),
            max_concurrent_workflow_tasks=int(source.get("MAX_CONCURRENT_WORKFLOW_TASKS", "10")),
            graceful_shutdown_timeout_seconds=float(
                source.get("GRACEFUL_SHUTDOWN_TIMEOUT_SECONDS", "15.0")
            ),
            connect_retry_interval_seconds=float(
                source.get("CONNECT_RETRY_INTERVAL_SECONDS", "2.0")
            ),
        )
