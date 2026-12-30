"""Outbox dispatch and reconciliation package (database access boundary)."""

from .boundaries import OutboxDispatchBoundary

__all__ = ["OutboxDispatchBoundary"]
