"""Temporal worker for isolated dbt execution.

The Rust workflow owns materialization state and Lake promotion. This worker
only turns a prepared immutable request into uploaded execution artifacts.
"""
import asyncio
import logging
import os
import time

from prometheus_client import Counter, Gauge, Histogram, start_http_server

from temporalio import activity
from temporalio.client import Client
from temporalio.exceptions import ApplicationError
from temporalio.worker import Worker

from app import RunRequest, RunnerExecutionError, execute_dbt_run

DBT_RUNNER_TASK_QUEUE = "learnsql-dbt-runner"
logger = logging.getLogger(__name__)
MATERIALIZATIONS = Counter("learnsql_dbt_materialization_total", "dbt activity terminal outcomes", ["outcome"])
EXECUTION_SECONDS = Histogram("learnsql_dbt_execution_duration_seconds", "dbt activity execution time", ["outcome"])
ACTIVE_SLOTS = Gauge("learnsql_dbt_runner_active_slots", "active dbt activity slots")


@activity.defn(name="learnsql.dbt.execute")
async def execute_dbt(payload: dict) -> dict:
    """Run one dbt process, heartbeat it, and return only artifact locations."""
    request = RunRequest.from_payload(payload)
    started_at = time.monotonic()
    ACTIVE_SLOTS.inc()
    logger.info(
        "dbt activity started run_id=%s workspace_id=%s",
        request.run_id,
        request.workspace_id,
    )
    stopped = asyncio.Event()

    async def heartbeat() -> None:
        while not stopped.is_set():
            activity.heartbeat({"run_id": str(request.run_id)})
            try:
                await asyncio.wait_for(stopped.wait(), timeout=15)
            except asyncio.TimeoutError:
                pass

    heartbeats = asyncio.create_task(heartbeat())
    try:
        result = await execute_dbt_run(request)
        MATERIALIZATIONS.labels("completed").inc()
        EXECUTION_SECONDS.labels("completed").observe(time.monotonic() - started_at)
        return result
    except asyncio.CancelledError:
        MATERIALIZATIONS.labels("cancelled").inc()
        EXECUTION_SECONDS.labels("cancelled").observe(time.monotonic() - started_at)
        logger.info("dbt activity cancelled", extra={"run_id": str(request.run_id)})
        raise
    except RunnerExecutionError as error:
        MATERIALIZATIONS.labels("failed").inc()
        EXECUTION_SECONDS.labels("failed").observe(time.monotonic() - started_at)
        raise ApplicationError(str(error), non_retryable=True) from error
    except Exception:
        MATERIALIZATIONS.labels("failed").inc()
        EXECUTION_SECONDS.labels("failed").observe(time.monotonic() - started_at)
        raise
    finally:
        ACTIVE_SLOTS.dec()
        stopped.set()
        await heartbeats


def configured_metrics_port(value: str | None = None) -> int:
    """Return a valid metrics listener port without starting external services."""
    metrics_port = int(
        value if value is not None else os.environ.get("PROMETHEUS_METRICS_PORT", "9100")
    )
    if not 1 <= metrics_port <= 65535:
        raise ValueError("PROMETHEUS_METRICS_PORT must be between 1 and 65535")
    return metrics_port


async def main() -> None:
    logging.basicConfig(level=os.environ.get("LOG_LEVEL", "INFO"))
    metrics_port = configured_metrics_port()
    start_http_server(metrics_port)
    address = os.environ.get("TEMPORAL_ADDRESS", "localhost:7233").removeprefix("http://")
    namespace = os.environ.get("TEMPORAL_NAMESPACE", "default")
    client = await Client.connect(address, namespace=namespace)
    logger.info("dbt Temporal worker started task_queue=%s metrics_port=%s", DBT_RUNNER_TASK_QUEUE, metrics_port)
    async with Worker(
        client,
        task_queue=DBT_RUNNER_TASK_QUEUE,
        activities=[execute_dbt],
        max_concurrent_activities=1,
    ):
        await asyncio.Future()


if __name__ == "__main__":
    asyncio.run(main())
