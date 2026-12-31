from __future__ import annotations

import asyncio
import unittest
from unittest.mock import AsyncMock, patch
from uuid import uuid4

from temporalio.activity import ActivityCancellationDetails
from temporalio.exceptions import ApplicationError

from portia_orchestrator.activities.query_execution import QueryExecutionActivities, RustQueryClient
from portia_orchestrator.contracts.payloads import QueryExecutionCommand


class QueryExecutionActivityTest(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        self.command = QueryExecutionCommand(
            uuid4(), uuid4(), "DUCKDB", "/data/example.duckdb", "SELECT 1", "EDITOR"
        )
        self.client = AsyncMock(spec=RustQueryClient)
        self.heartbeats = []
        self.activity = QueryExecutionActivities(
            self.client, poll_interval=0, heartbeat=self.heartbeats.append
        )

    def running(self, heartbeat_at, lease_active=True):
        return {
            "operation_id": str(self.command.execution_id),
            "status": "RUNNING",
            "heartbeat_at": heartbeat_at,
            "lease_active": lease_active,
        }

    async def test_expired_lease_requires_another_temporal_attempt(self):
        self.client.submit.side_effect = [self.running("one"), self.running("three")]
        self.client.inspect.side_effect = [
            self.running("one"), OSError("worker restarting"), self.running("two"),
            self.running("two", False),
            {
                "status": "COMPLETED",
                "result": {
                    "rows": [{"answer": 1}], "columns": ["answer"], "rowCount": 1,
                    "executionTimeMs": 2.0, "truncated": False,
                },
            },
        ]
        with self.assertRaisesRegex(ApplicationError, "lost its lease"):
            await self.activity.execute(self.command.to_dict())
        self.assertEqual(self.client.submit.await_count, 1)

        result = await self.activity.execute(self.command.to_dict())
        self.assertEqual(result["rows"], [{"answer": 1}])
        self.assertEqual([beat["heartbeat_at"] for beat in self.heartbeats], ["one", "two", "three"])
        self.assertEqual(self.client.submit.await_count, 2)

    async def test_cancellation_during_submit_uses_the_stable_operation_id(self):
        submitting = asyncio.Event()

        async def lost_reply(_command):
            submitting.set()
            await asyncio.Future()

        self.client.submit.side_effect = lost_reply
        task = asyncio.create_task(self.activity.execute(self.command.to_dict()))
        await submitting.wait()
        task.cancel()
        with self.assertRaises(asyncio.CancelledError):
            await task
        self.client.cancel.assert_awaited_once_with(self.command)

    async def test_heartbeat_timeout_leaves_the_operation_available_for_retry(self):
        self.client.submit.side_effect = asyncio.CancelledError
        with (
            patch("temporalio.activity.in_activity", return_value=True),
            patch(
                "temporalio.activity.cancellation_details",
                return_value=ActivityCancellationDetails(timed_out=True),
            ),
            self.assertRaises(asyncio.CancelledError),
        ):
            await self.activity.execute(self.command.to_dict())
        self.client.cancel.assert_not_awaited()
