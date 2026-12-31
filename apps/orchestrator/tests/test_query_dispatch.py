from __future__ import annotations

import json
import unittest
from dataclasses import replace
from types import SimpleNamespace
from unittest.mock import AsyncMock, Mock, patch
from uuid import uuid4

from temporalio.client import WorkflowExecutionStatus
from temporalio.common import WorkflowIDReusePolicy
from temporalio.exceptions import WorkflowAlreadyStartedError

from portia_orchestrator.dispatch.postgres import DispatchRow, PostgresDispatchRepository
from portia_orchestrator.dispatch.service import QueryDispatcher
from portia_orchestrator.workflows.query_execution import QueryExecutionWorkflow


class QueryDispatchTests(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        self.queue = "portia-jobs-py-v1"
        task, workspace = uuid4(), uuid4()
        self.row = DispatchRow(
            uuid4(), task, workspace, f"query-execution-{task}", 1,
            json.dumps({
                "execution_id": str(task), "workspace_id": str(workspace),
                "environment_provider": "DUCKDB", "environment_db_path": "/test.duckdb",
                "sql_text": "SELECT 42", "purpose": "EDITOR",
            }),
            1, uuid4(), None, False,
        )
        self.repository = AsyncMock(spec=PostgresDispatchRepository)
        self.repository.claim.return_value = self.row
        self.client = Mock()
        self.run_id = uuid4()
        self.handle = Mock(
            first_execution_run_id=str(self.run_id),
            describe=AsyncMock(return_value=SimpleNamespace(
                workflow_type="QueryExecutionWorkflow", task_queue=self.queue,
                run_id=str(self.run_id), status=WorkflowExecutionStatus.RUNNING,
            )),
            cancel=AsyncMock(),
        )
        self.client.start_workflow = AsyncMock(return_value=self.handle)
        self.client.get_workflow_handle.return_value = self.handle
        self.dispatcher = QueryDispatcher(self.repository, self.client, self.queue)

    async def test_start_then_lost_ack_recovers_original_run(self):
        self.repository.settle_dispatch.side_effect = ConnectionError("lost database connection")
        with self.assertRaises(ConnectionError):
            await self.dispatcher.dispatch_once()
        options = self.client.start_workflow.call_args.kwargs
        self.assertEqual(options["id"], self.row.workflow_id)
        self.assertEqual(options["id_reuse_policy"], WorkflowIDReusePolicy.REJECT_DUPLICATE)
        self.assertEqual(options["task_queue"], self.queue)

        self.repository.settle_dispatch.reset_mock(side_effect=True)
        reclaimed = replace(self.row, attempt=2, lease_owner=uuid4())
        self.repository.claim.return_value = reclaimed
        self.client.start_workflow.side_effect = WorkflowAlreadyStartedError(
            self.row.workflow_id, "QueryExecutionWorkflow", run_id=str(self.run_id),
        )
        self.assertEqual(await self.dispatcher.dispatch_once(), 1)
        self.client.get_workflow_handle.assert_called_once_with(
            self.row.workflow_id, run_id=str(self.run_id),
        )
        self.repository.settle_dispatch.assert_awaited_once_with(reclaimed, run_id=self.run_id)

    async def test_duplicate_with_unexpected_queue_is_not_acknowledged(self):
        self.client.start_workflow.side_effect = WorkflowAlreadyStartedError(
            self.row.workflow_id, "QueryExecutionWorkflow", run_id=str(self.run_id),
        )
        self.handle.describe.return_value.task_queue = "portia-jobs"
        self.assertEqual(await self.dispatcher.dispatch_once(), 0)
        self.repository.settle_dispatch.assert_awaited_once_with(
            self.row, error="Query workflow identity conflict",
        )

    async def test_invalid_command_never_starts(self):
        invalid = replace(self.row, workspace_id=uuid4())
        self.repository.claim.return_value = invalid
        self.assertEqual(await self.dispatcher.dispatch_once(), 0)
        self.client.start_workflow.assert_not_called()
        self.repository.settle_dispatch.assert_awaited_once_with(
            invalid, error="Invalid accepted query command",
        )

    async def test_cancelled_before_start_does_not_start_workflow(self):
        row = replace(self.row, cancel_requested=True)
        self.repository.claim.return_value = row
        with patch.object(self.dispatcher, "_describe_existing", AsyncMock(return_value=None)):
            self.assertEqual(await self.dispatcher.dispatch_once(), 0)
        self.client.start_workflow.assert_not_called()
        self.repository.settle_dispatch.assert_awaited_once_with(row, run_id=None)

    async def test_expired_temporal_history_does_not_restart_a_finished_query(self):
        row = replace(self.row, already_terminal=True)
        self.repository.claim.return_value = row
        with patch.object(self.dispatcher, "_describe_existing", AsyncMock(return_value=None)):
            self.assertEqual(await self.dispatcher.dispatch_once(), 0)
        self.client.start_workflow.assert_not_called()
        self.repository.settle_dispatch.assert_awaited_once_with(row, run_id=None)

    async def test_reconcile_signals_the_persisted_run(self):
        row = replace(self.row, temporal_run_id=self.run_id, cancel_requested=True)
        self.repository.reconciliation_batch.return_value = [row]
        await self.dispatcher.reconcile_once()
        self.handle.cancel.assert_awaited_once()
        self.client.get_workflow_handle.assert_called_with(self.row.workflow_id, run_id=str(self.run_id))
        self.repository.record_reconciliation.assert_awaited_once_with(row)

    async def test_reconcile_closed_workflow_without_result(self):
        row = replace(self.row, temporal_run_id=self.run_id)
        self.repository.reconciliation_batch.return_value = [row]
        self.handle.describe.return_value.status = WorkflowExecutionStatus.FAILED
        await self.dispatcher.reconcile_once()
        self.repository.record_reconciliation.assert_awaited_once_with(
            row, error="Query workflow closed without a published result (FAILED)",
        )

    async def test_actual_query_workflow_activity_policy(self):
        command = json.loads(self.row.command_payload)
        with patch("temporalio.workflow.execute_activity", new_callable=AsyncMock) as execute:
            await QueryExecutionWorkflow().run(command)
        self.assertEqual(execute.call_args.args, ("portia.query.execute_durable", command))
        options = execute.call_args.kwargs
        self.assertEqual(options["heartbeat_timeout"].total_seconds(), 10)
        self.assertEqual(options["retry_policy"].maximum_attempts, 2)
