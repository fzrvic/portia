"""Temporal Python worker entrypoint for Portia orchestration."""
from __future__ import annotations

import asyncio
import logging
import signal
from collections.abc import Awaitable, Callable
from contextlib import AsyncExitStack, suppress
from datetime import timedelta
from typing import Any

from prometheus_client import CollectorRegistry
from temporalio.client import Client
from temporalio.worker import Worker

from .activities import SmokeActivities, SmokeMetrics
from .activities.query_execution import QueryExecutionActivities, RustQueryClient
from .config import OrchestratorConfig
from .dispatch import connect_dispatcher
from .logging import configure_logging
from .readiness import ProbeServer, ReadinessState
from .workflows import WORKFLOWS
from .workflows.query_execution import QueryExecutionWorkflow

logger = logging.getLogger(__name__)


async def _default_connect(config: OrchestratorConfig) -> Client:
    return await Client.connect(
        config.temporal_address,
        namespace=config.temporal_namespace,
        identity=config.worker_identity,
    )


async def _default_health_check(client: Any) -> bool:
    await client.service_client.check_health()
    return True


def _default_worker_factory(
    client: Any,
    config: OrchestratorConfig,
    activities: list[Any],
) -> Any:
    return Worker(
        client,
        task_queue=config.task_queue,
        workflows=[*WORKFLOWS, QueryExecutionWorkflow] if config.rust_execution_token else WORKFLOWS,
        activities=activities,
        max_concurrent_activities=config.max_concurrent_activities,
        max_concurrent_workflow_tasks=config.max_concurrent_workflow_tasks,
        graceful_shutdown_timeout=timedelta(seconds=config.graceful_shutdown_timeout_seconds),
    )


class OrchestratorWorkerApp:
    """Owns probe server, Temporal connection retries, worker polling, and shutdown."""

    def __init__(
        self,
        config: OrchestratorConfig,
        *,
        registry: CollectorRegistry | None = None,
        connect_fn: Callable[[OrchestratorConfig], Awaitable[Any]] | None = None,
        worker_factory: Callable[[Any, OrchestratorConfig, list[Any]], Any] | None = None,
        health_check_fn: Callable[[Any], Awaitable[bool]] | None = None,
    ) -> None:
        self.config = config
        self.registry = registry if registry is not None else CollectorRegistry()
        self._connect_fn = connect_fn if connect_fn is not None else _default_connect
        self._worker_factory = (
            worker_factory if worker_factory is not None else _default_worker_factory
        )
        self._health_check_fn = (
            health_check_fn if health_check_fn is not None else _default_health_check
        )
        self.readiness = ReadinessState(
            task_queue=config.task_queue,
            namespace=config.temporal_namespace,
            worker_identity=config.worker_identity,
            registry=self.registry,
        )
        self.probe_server = ProbeServer(
            self.readiness,
            host=config.health_host,
            port=config.health_port,
        )
        self.smoke_metrics = SmokeMetrics(self.registry)

    async def _connect_until_ready(self, shutdown_event: asyncio.Event) -> Any | None:
        attempt = 0
        while not shutdown_event.is_set():
            attempt += 1
            try:
                client = await self._connect_fn(self.config)
                logger.info(
                    "connected to Temporal",
                    extra={
                        "event": "temporal_connected",
                        "temporal_address": self.config.temporal_address,
                        "attempt": attempt,
                    },
                )
                return client
            except Exception as error:
                self.readiness.mark_starting(f"waiting for Temporal: {error}")
                logger.warning(
                    "Temporal connection failed; retrying",
                    extra={
                        "event": "temporal_connect_retry",
                        "temporal_address": self.config.temporal_address,
                        "attempt": attempt,
                        "retry_in_seconds": self.config.connect_retry_interval_seconds,
                        "error": str(error),
                    },
                )
                try:
                    await asyncio.wait_for(
                        shutdown_event.wait(),
                        timeout=self.config.connect_retry_interval_seconds,
                    )
                except asyncio.TimeoutError:
                    continue
        return None

    async def run(self, shutdown_event: asyncio.Event | None = None) -> None:
        stop_event = shutdown_event if shutdown_event is not None else asyncio.Event()
        await self.probe_server.start()
        try:
            client = await self._connect_until_ready(stop_event)
            if client is None:
                self.readiness.mark_draining("shutdown before Temporal connected")
                return

            self.readiness.set_health_check(lambda: self._health_check_fn(client))
            smoke_activities = SmokeActivities(
                worker_identity=self.config.worker_identity,
                task_queue=self.config.task_queue,
                metrics=self.smoke_metrics,
            )
            activities = [smoke_activities.echo]
            if self.config.rust_execution_token:
                query_activities = QueryExecutionActivities(
                    RustQueryClient(self.config.rust_execution_url, self.config.rust_execution_token)
                )
                activities.extend([query_activities.execute, query_activities.execute_for_workflow])
            worker = self._worker_factory(
                client,
                self.config,
                activities,
            )
            async with AsyncExitStack() as stack:
                dispatcher = None
                if self.config.dispatch_database_url and self.config.rust_execution_token:
                    dispatcher = await stack.enter_async_context(connect_dispatcher(
                        self.config.dispatch_database_url, client, self.config.task_queue,
                    ))
                await stack.enter_async_context(worker)
                if dispatcher is not None:
                    task = asyncio.create_task(dispatcher.run(
                        stop_event, self.config.dispatch_poll_seconds,
                    ))

                    async def stop_dispatcher() -> None:
                        task.cancel()
                        with suppress(asyncio.CancelledError):
                            await task

                    stack.push_async_callback(stop_dispatcher)
                self.readiness.mark_ready()
                logger.info(
                    "worker started",
                    extra={
                        "event": "worker_started",
                        "task_queue": self.config.task_queue,
                        "namespace": self.config.temporal_namespace,
                        "worker_identity": self.config.worker_identity,
                        "health_port": self.probe_server.port,
                    },
                )
                await stop_event.wait()
                self.readiness.mark_draining("graceful shutdown")
                logger.info(
                    "worker draining",
                    extra={
                        "event": "worker_draining",
                        "task_queue": self.config.task_queue,
                        "worker_identity": self.config.worker_identity,
                    },
                )
        except Exception as error:
            self.readiness.mark_failed(str(error))
            logger.exception(
                "worker failed",
                extra={"event": "worker_failed", "error": str(error)},
            )
            raise
        finally:
            self.readiness.mark_draining("stopped")
            await self.probe_server.close()
            logger.info(
                "worker stopped",
                extra={
                    "event": "worker_stopped",
                    "task_queue": self.config.task_queue,
                    "worker_identity": self.config.worker_identity,
                },
            )


async def _run_with_signals(config: OrchestratorConfig) -> None:
    shutdown_event = asyncio.Event()
    loop = asyncio.get_running_loop()
    for sig in (signal.SIGINT, signal.SIGTERM):
        try:
            loop.add_signal_handler(sig, shutdown_event.set)
        except NotImplementedError:
            pass
    app = OrchestratorWorkerApp(config)
    await app.run(shutdown_event)


def main() -> None:
    config = OrchestratorConfig.from_env()
    configure_logging(
        config.log_level,
        service="portia-orchestrator",
        context={
            "task_queue": config.task_queue,
            "namespace": config.temporal_namespace,
            "worker_identity": config.worker_identity,
        },
    )
    asyncio.run(_run_with_signals(config))


if __name__ == "__main__":
    main()
