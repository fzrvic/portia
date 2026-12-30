"""Smoke activity implementation and low-cardinality Prometheus metrics."""
from __future__ import annotations

import asyncio
import logging
import time
from collections.abc import Callable
from typing import Any

from prometheus_client import CollectorRegistry, Counter, Histogram
from temporalio import activity
from temporalio.exceptions import ApplicationError

from ..contracts.smoke import (
    SMOKE_ECHO_ACTIVITY_NAME,
    SmokeEchoInput,
    SmokeEchoOutput,
)

logger = logging.getLogger(__name__)


class SmokeMetrics:
    """Tracks bounded-cardinality smoke activity outcome metrics."""

    def __init__(self, registry: CollectorRegistry | None = None) -> None:
        target_registry = registry if registry is not None else CollectorRegistry()
        self.total = Counter(
            "portia_orchestrator_smoke_activities_total",
            "Total orchestrator smoke activity terminal outcomes",
            ["outcome"],
            registry=target_registry,
        )
        self.duration_seconds = Histogram(
            "portia_orchestrator_smoke_activity_duration_seconds",
            "Duration of orchestrator smoke activities in seconds",
            ["outcome"],
            registry=target_registry,
        )

    def observe(self, outcome: str, duration: float) -> None:
        self.total.labels(outcome=outcome).inc()
        self.duration_seconds.labels(outcome=outcome).observe(duration)


class SmokeActivities:
    def __init__(
        self,
        *,
        worker_identity: str,
        task_queue: str,
        metrics: SmokeMetrics | None = None,
        heartbeat_fn: Callable[..., Any] | None = None,
    ) -> None:
        self._worker_identity = worker_identity
        self._task_queue = task_queue
        self._metrics = metrics
        self._heartbeat = heartbeat_fn if heartbeat_fn is not None else activity.heartbeat

    @activity.defn(name=SMOKE_ECHO_ACTIVITY_NAME)
    async def echo(self, payload: SmokeEchoInput) -> SmokeEchoOutput:
        started_at = time.monotonic()
        if not payload.message or not payload.message.strip():
            if self._metrics is not None:
                self._metrics.observe("failed", time.monotonic() - started_at)
            raise ApplicationError("Smoke message cannot be empty", non_retryable=True)

        logger.info(
            "smoke activity started",
            extra={
                "event": "smoke_activity_started",
                "workflow_id": payload.workflow_id,
                "task_queue": self._task_queue,
            },
        )
        try:
            self._heartbeat({"workflow_id": payload.workflow_id})
            output = SmokeEchoOutput(
                echoed_message=payload.message,
                worker_identity=self._worker_identity,
                task_queue=self._task_queue,
            )
            if self._metrics is not None:
                self._metrics.observe("completed", time.monotonic() - started_at)
            logger.info(
                "smoke activity completed",
                extra={
                    "event": "smoke_activity_completed",
                    "workflow_id": payload.workflow_id,
                    "task_queue": self._task_queue,
                },
            )
            return output
        except asyncio.CancelledError:
            if self._metrics is not None:
                self._metrics.observe("cancelled", time.monotonic() - started_at)
            logger.info(
                "smoke activity cancelled",
                extra={
                    "event": "smoke_activity_cancelled",
                    "workflow_id": payload.workflow_id,
                    "task_queue": self._task_queue,
                },
            )
            raise
        except Exception:
            if self._metrics is not None:
                self._metrics.observe("failed", time.monotonic() - started_at)
            raise
