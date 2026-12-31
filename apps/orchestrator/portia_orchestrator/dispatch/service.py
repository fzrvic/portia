"""Durable Temporal start, cancellation and reconciliation for the query pilot."""
from __future__ import annotations

import asyncio
import json
import logging
from datetime import timedelta
from uuid import UUID

from temporalio.client import Client, WorkflowExecutionStatus
from temporalio.common import WorkflowIDReusePolicy
from temporalio.exceptions import WorkflowAlreadyStartedError
from temporalio.service import RPCError, RPCStatusCode

from ..contracts.identity import DurableTaskKind
from ..contracts.payloads import QueryExecutionCommand
from ..contracts.policies import MAX_DISPATCH_ATTEMPTS, WORKFLOW_POLICIES
from ..workflows.query_execution import QueryExecutionWorkflow
from .postgres import DispatchRow, PostgresDispatchRepository

logger = logging.getLogger(__name__)
QUERY_KIND = DurableTaskKind.QUERY_EXECUTION
QUERY_POLICY = WORKFLOW_POLICIES[QUERY_KIND]
RPC_TIMEOUT = timedelta(seconds=5)


class QueryDispatcher:
    def __init__(self, repository: PostgresDispatchRepository, client: Client, queue: str):
        self._repository = repository
        self._client = client
        self._queue = queue

    async def dispatch_once(self) -> int:
        row = await self._repository.claim()
        if row is None:
            return 0

        try:
            command = self._command(row)
        except ValueError:
            await self._repository.settle_dispatch(row, error="Invalid accepted query command")
            return 0

        try:
            run_id = await self._start(row, command)
        except ValueError:
            await self._repository.settle_dispatch(row, error="Query workflow identity conflict")
            return 0
        except RPCError as error:
            # A timed-out start may already exist. The next lease attempts
            # the same ID and describes the existing run on conflict.
            delay = 5 * 2 ** min(row.attempt, 6)
            if row.attempt >= MAX_DISPATCH_ATTEMPTS:
                if error.status in {
                    RPCStatusCode.DEADLINE_EXCEEDED, RPCStatusCode.UNAVAILABLE,
                    RPCStatusCode.UNKNOWN, RPCStatusCode.CANCELLED,
                    RPCStatusCode.INTERNAL,
                }:
                    # Never declare an ambiguous server-side start failed.
                    delay = 300
                else:
                    delay = None
            await self._repository.settle_dispatch(
                row, error=f"Query workflow dispatch failed ({error.status.name})", delay=delay,
            )
            return 0
        await self._repository.settle_dispatch(row, run_id=run_id)
        return int(run_id is not None)

    def _command(self, row: DispatchRow) -> QueryExecutionCommand:
        payload = json.loads(row.command_payload)
        if not isinstance(payload, dict) or row.schema_version != QUERY_POLICY.command_schema_version:
            raise ValueError("Unsupported query command")
        command = QueryExecutionCommand.from_dict(payload)
        if (
            command.execution_id != row.task_id or command.workspace_id != row.workspace_id
            or row.workflow_id != QUERY_KIND.format_workflow_id(row.task_id)
        ):
            raise ValueError("Query command does not match its dispatch identity")
        return command

    async def _start(self, row: DispatchRow, command: QueryExecutionCommand) -> UUID | None:
        if row.cancel_requested or row.already_terminal:
            # The projection still exists after Temporal retention expires.
            # A closed query must never be restarted when its outbox lease is recovered.
            existing = await self._describe_existing(row)
            return UUID(existing.run_id) if existing is not None else None
        try:
            handle = await self._client.start_workflow(
                QueryExecutionWorkflow.run, command.to_dict(),
                id=row.workflow_id, task_queue=self._queue,
                execution_timeout=timedelta(seconds=QUERY_POLICY.execution_timeout_seconds),
                id_reuse_policy=WorkflowIDReusePolicy.REJECT_DUPLICATE,
                rpc_timeout=RPC_TIMEOUT,
            )
        except WorkflowAlreadyStartedError as error:
            existing = await self._describe_existing(row, error.run_id or None)
            if existing is None:
                raise ValueError("Duplicate workflow could not be verified") from error
            return UUID(existing.run_id)
        if not handle.first_execution_run_id:
            raise ValueError("Temporal did not return a run ID")
        return UUID(handle.first_execution_run_id)

    async def _describe_existing(self, row: DispatchRow, run_id: str | None = None):
        handle = self._client.get_workflow_handle(row.workflow_id, run_id=run_id)
        try:
            existing = await handle.describe(rpc_timeout=RPC_TIMEOUT)
        except RPCError as error:
            if error.status == RPCStatusCode.NOT_FOUND:
                return None
            raise
        if (existing.workflow_type != QUERY_POLICY.rust_workflow_name
                or existing.task_queue != self._queue):
            raise ValueError("Existing workflow has a different type or queue")
        return existing

    async def reconcile_once(self) -> None:
        await asyncio.gather(*(self._reconcile(row) for row in await self._repository.reconciliation_batch()))

    async def _reconcile(self, row: DispatchRow) -> None:
        try:
            run_id = str(row.temporal_run_id)
            existing = await self._describe_existing(row, run_id)
            if existing is None:
                await self._repository.record_reconciliation(
                    row, error="Query workflow history is unavailable",
                )
            elif existing.status == WorkflowExecutionStatus.RUNNING:
                if row.cancel_requested:
                    handle = self._client.get_workflow_handle(row.workflow_id, run_id=run_id)
                    await handle.cancel(rpc_timeout=RPC_TIMEOUT)
                await self._repository.record_reconciliation(row)
            elif existing.status == WorkflowExecutionStatus.CANCELED:
                await self._repository.record_reconciliation(row, cancelled=True)
            else:
                status = existing.status.name if existing.status is not None else "UNKNOWN"
                await self._repository.record_reconciliation(
                    row, error=f"Query workflow closed without a published result ({status})",
                )
        except (RPCError, ValueError):
            logger.warning("Could not reconcile query workflow %s", row.workflow_id)
            await self._repository.record_reconciliation(row)

    async def run(self, stop: asyncio.Event, poll_seconds: float) -> None:
        while not stop.is_set():
            try:
                await self.dispatch_once()
                await self.reconcile_once()
            except asyncio.CancelledError:
                raise
            except Exception as error:
                logger.warning("Query dispatch pass failed (%s)", type(error).__name__)
            try:
                await asyncio.wait_for(stop.wait(), timeout=poll_seconds)
            except TimeoutError:
                pass
