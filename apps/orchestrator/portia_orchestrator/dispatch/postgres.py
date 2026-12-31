"""PostgreSQL persistence for Python-owned workflow dispatch and reconciliation."""
from __future__ import annotations

from dataclasses import dataclass
from typing import Any
from uuid import UUID, uuid4


@dataclass(frozen=True)
class DispatchRow:
    id: UUID
    task_id: UUID
    workspace_id: UUID
    workflow_id: str
    schema_version: int
    command_payload: str
    attempt: int
    lease_owner: UUID | None
    temporal_run_id: UUID | None
    cancel_requested: bool
    already_terminal: bool = False


class PostgresDispatchRepository:
    def __init__(self, pool: Any, queue: str) -> None:
        self._pool = pool
        self._queue = queue

    async def claim(self) -> DispatchRow | None:
        row = await self._pool.fetchrow(
            """
            WITH candidate AS (
                SELECT d.id
                FROM workflow_dispatch_outbox d
                WHERE d.orchestrator = 'python' AND d.task_queue = $1
                  AND d.task_kind = 'query_execution'
                  AND d.status IN ('PENDING', 'LEASED')
                  AND d.next_attempt_at <= clock_timestamp()
                  AND (d.leased_until IS NULL OR d.leased_until <= clock_timestamp())
                ORDER BY d.next_attempt_at, d.created_at, d.id
                LIMIT 1 FOR UPDATE SKIP LOCKED
            ), leased AS (
                UPDATE workflow_dispatch_outbox d
                SET status = 'LEASED', attempt = attempt + 1, lease_owner = $2,
                    leased_until = clock_timestamp() + interval '60 seconds',
                    updated_at = clock_timestamp()
                FROM candidate WHERE d.id = candidate.id
                RETURNING d.*
            )
            SELECT d.id, d.task_id, d.workspace_id, d.workflow_id, d.schema_version,
                   d.command_payload::text, d.attempt, d.lease_owner, d.temporal_run_id,
                   COALESCE(q.cancel_requested, false) AS cancel_requested,
                   COALESCE(q.status IN ('COMPLETED', 'FAILED', 'CANCELLED'), true)
                       AS already_terminal
            FROM leased d LEFT JOIN query_executions q
                ON q.id = d.task_id AND q.workspace_id = d.workspace_id
            """,
            self._queue, uuid4(),
        )
        return DispatchRow(**dict(row)) if row else None

    async def settle_dispatch(
        self, row: DispatchRow, *, run_id: UUID | None = None,
        error: str | None = None, delay: int | None = None,
    ) -> None:
        status = "ACKNOWLEDGED" if error is None else "FAILED" if delay is None else "PENDING"
        async with self._pool.acquire() as connection, connection.transaction():
            settled = await connection.fetchval(
                """
                UPDATE workflow_dispatch_outbox
                SET status = $3, temporal_run_id = $4, error_message = $5,
                    next_attempt_at = clock_timestamp() + COALESCE($6::int, 0) * interval '1 second',
                    leased_until = NULL, lease_owner = NULL, updated_at = clock_timestamp()
                WHERE id = $1 AND lease_owner = $2 AND status = 'LEASED'
                  AND leased_until > clock_timestamp()
                RETURNING id
                """,
                row.id, row.lease_owner, status, run_id, error, delay,
            )
            if settled is not None and status == "FAILED":
                await self._settle_query(connection, row, error)

    async def reconciliation_batch(self) -> list[DispatchRow]:
        rows = await self._pool.fetch(
            """
            SELECT d.id, d.task_id, d.workspace_id, d.workflow_id, d.schema_version,
                   d.command_payload::text, d.attempt, d.lease_owner, d.temporal_run_id,
                   q.cancel_requested
            FROM workflow_dispatch_outbox d
            JOIN query_executions q ON q.id = d.task_id AND q.workspace_id = d.workspace_id
            WHERE d.orchestrator = 'python' AND d.task_queue = $1 AND d.task_kind = 'query_execution'
              AND d.status = 'ACKNOWLEDGED' AND d.temporal_run_id IS NOT NULL
              AND d.workflow_closed_at IS NULL
              AND (q.status IN ('QUEUED', 'RUNNING') OR q.cancel_requested)
              AND (d.reconciled_at IS NULL OR
                   d.reconciled_at <= clock_timestamp() - interval '5 seconds')
            ORDER BY d.reconciled_at NULLS FIRST, d.created_at, d.id
            LIMIT 10
            """,
            self._queue,
        )
        return [DispatchRow(**dict(row)) for row in rows]

    async def record_reconciliation(
        self, row: DispatchRow, *, error: str | None = None, cancelled: bool = False,
    ) -> None:
        async with self._pool.acquire() as connection, connection.transaction():
            await connection.execute(
                """
                UPDATE workflow_dispatch_outbox
                SET reconciled_at = clock_timestamp(),
                    workflow_closed_at = CASE WHEN $2 THEN clock_timestamp() ELSE workflow_closed_at END
                WHERE id = $1
                """,
                row.id, error is not None or cancelled,
            )
            if error is not None or cancelled:
                await self._settle_query(connection, row, error)

    async def _settle_query(
        self, connection: Any, row: DispatchRow, error: str | None,
    ) -> None:
        updated = await connection.fetchval(
            """
            UPDATE query_executions
            SET status = CASE WHEN cancel_requested OR $3::text IS NULL
                              THEN 'CANCELLED' ELSE 'FAILED' END,
                error_message = CASE WHEN cancel_requested OR $3::text IS NULL
                                     THEN 'Query cancelled' ELSE $3 END,
                completed_at = clock_timestamp(), operation_attempt = NULL,
                operation_lease_until = NULL
            WHERE id = $1 AND workspace_id = $2 AND status IN ('QUEUED', 'RUNNING')
            RETURNING id
            """,
            row.task_id, row.workspace_id, error,
        )
        if updated is not None:
            await connection.execute("SELECT pg_notify('query_execution_events', $1)", str(updated))
