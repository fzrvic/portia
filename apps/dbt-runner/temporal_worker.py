"""Temporal worker for isolated dbt execution.

The Rust workflow owns materialization state and Lake promotion. This worker
only turns a prepared immutable request into uploaded execution artifacts.
"""
import asyncio
import logging
import os

from temporalio import activity
from temporalio.client import Client
from temporalio.exceptions import ApplicationError
from temporalio.worker import Worker

from app import RunRequest, RunnerExecutionError, execute_dbt_run

DBT_RUNNER_TASK_QUEUE = "learnsql-dbt-runner"
logger = logging.getLogger(__name__)


@activity.defn(name="learnsql.dbt.execute")
async def execute_dbt(payload: dict) -> dict:
    """Run one dbt process, heartbeat it, and return only artifact locations."""
    request = RunRequest.from_payload(payload)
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
        return await execute_dbt_run(request)
    except asyncio.CancelledError:
        logger.info("dbt activity cancelled", extra={"run_id": str(request.run_id)})
        raise
    except RunnerExecutionError as error:
        raise ApplicationError(str(error), non_retryable=True) from error
    finally:
        stopped.set()
        await heartbeats


async def main() -> None:
    logging.basicConfig(level=os.environ.get("LOG_LEVEL", "INFO"))
    address = os.environ.get("TEMPORAL_ADDRESS", "localhost:7233").removeprefix("http://")
    namespace = os.environ.get("TEMPORAL_NAMESPACE", "default")
    client = await Client.connect(address, namespace=namespace)
    logger.info("dbt Temporal worker started", extra={"task_queue": DBT_RUNNER_TASK_QUEUE})
    async with Worker(
        client,
        task_queue=DBT_RUNNER_TASK_QUEUE,
        activities=[execute_dbt],
        max_concurrent_activities=1,
    ):
        await asyncio.Future()


if __name__ == "__main__":
    asyncio.run(main())
