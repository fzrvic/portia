"""Dispatch boundary reserved for outbox leasing, start/cancel, and reconciliation.

Database access in portia-orchestrator MUST remain strictly inside this package.
Card 04 will implement PostgreSQL outbox leasing and Temporal dispatch here.
"""
from __future__ import annotations

from typing import Protocol


class OutboxDispatchBoundary(Protocol):
    """Placeholder contract for Card 04 Python outbox dispatch and reconciliation."""

    async def dispatch_once(self) -> int:
        """Claim and dispatch one batch of outbox rows assigned to the Python queue."""
        ...
