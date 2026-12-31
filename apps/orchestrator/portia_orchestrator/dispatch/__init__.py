"""Outbox dispatch and reconciliation (database access boundary)."""
from __future__ import annotations

from collections.abc import AsyncIterator
from contextlib import asynccontextmanager

from temporalio.client import Client

from .postgres import PostgresDispatchRepository
from .service import QueryDispatcher


@asynccontextmanager
async def connect_dispatcher(
    database_url: str, client: Client, queue: str,
) -> AsyncIterator[QueryDispatcher]:
    import asyncpg

    async with asyncpg.create_pool(
        database_url, min_size=1, max_size=3, timeout=5, command_timeout=5,
    ) as pool:
        yield QueryDispatcher(PostgresDispatchRepository(pool, queue), client, queue)
