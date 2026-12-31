"""Private Rust query execution transport for Temporal activities."""
from __future__ import annotations

import asyncio
import json
import logging
from collections.abc import Callable
from typing import Any
from urllib.error import HTTPError
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, ProxyHandler, Request, build_opener

from temporalio import activity
from temporalio.exceptions import ApplicationError

from ..contracts.payloads import QueryExecutionCommand, QueryExecutionOutput

logger = logging.getLogger(__name__)


class _NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class RustQueryClient:
    def __init__(self, url: str, token: str) -> None:
        address = urlsplit(url)
        if (
            address.scheme not in ("http", "https")
            or not address.hostname
            or address.username is not None
            or address.query
            or address.fragment
            or address.path not in ("", "/")
        ):
            raise ValueError("RUST_EXECUTION_URL must be the private server origin")
        if not token or any(not 33 <= ord(character) <= 126 for character in token):
            raise ValueError("Invalid RUST_EXECUTION_TOKEN")
        self._url = url.rstrip("/")
        self._token = token
        self._opener = build_opener(ProxyHandler({}), _NoRedirect())

    async def submit(self, command: QueryExecutionCommand) -> dict[str, Any]:
        return await asyncio.to_thread(
            self._request, "POST", command, {"command_version": 1, "command": command.to_dict()}
        )

    async def inspect(self, command: QueryExecutionCommand) -> dict[str, Any]:
        return await asyncio.to_thread(self._request, "GET", command)

    async def cancel(self, command: QueryExecutionCommand) -> dict[str, Any]:
        return await asyncio.to_thread(self._request, "DELETE", command)

    def _request(
        self, method: str, command: QueryExecutionCommand, body: dict[str, Any] | None = None
    ) -> dict[str, Any]:
        url = f"{self._url}/internal/v1/workspaces/{command.workspace_id}/queries/{command.execution_id}"
        request = Request(
            url,
            method=method,
            headers={"Authorization": f"Bearer {self._token}", "Content-Type": "application/json"},
            data=json.dumps(body).encode() if body is not None else None,
        )
        try:
            with self._opener.open(request, timeout=3) as response:
                payload = json.load(response)
        except HTTPError as error:
            status = error.code
            error.close()
            raise ApplicationError(
                f"Rust query execution returned HTTP {status}",
                non_retryable=status < 500 and status not in (408, 429),
            ) from None
        if payload["operation_id"] != str(command.execution_id):
            raise ApplicationError("Unexpected Rust query operation ID", non_retryable=True)
        return payload


class QueryExecutionActivities:
    def __init__(
        self,
        client: RustQueryClient,
        *,
        poll_interval: float = 1.0,
        heartbeat: Callable[..., None] = activity.heartbeat,
    ) -> None:
        self._client = client
        self._poll_interval = poll_interval
        self._heartbeat = heartbeat

    @activity.defn(name="portia.query.execute_durable")
    async def execute_for_workflow(self, payload: dict[str, Any]) -> None:
        await self.execute(payload)

    @activity.defn(name="portia.query.execute_private")
    async def execute(self, payload: dict[str, Any]) -> dict[str, Any]:
        command = QueryExecutionCommand.from_dict(payload)
        try:
            return await self._observe(command)
        except asyncio.CancelledError:
            # A cancelled submit may already have been accepted by Rust. The
            # stable operation ID can be cancelled even before submit replies.
            if not activity.in_activity():
                await self._cancel(command)
            else:
                details = activity.cancellation_details()
                if details is not None and details.cancel_requested:
                    await self._cancel(command)
            raise

    async def _observe(self, command: QueryExecutionCommand) -> dict[str, Any]:
        operation = await self._client.submit(command)
        last_heartbeat = None
        while True:
            status = operation["status"]
            if status == "COMPLETED":
                result = operation["result"]
                return QueryExecutionOutput.from_dict(
                    {"execution_id": str(command.execution_id), "error": None,
                     "columns": result["columns"], "rows": result["rows"],
                     "row_count": result["rowCount"], "truncated": result["truncated"],
                     "execution_time_ms": result["executionTimeMs"]}
                ).to_dict()
            if status == "FAILED":
                return QueryExecutionOutput(
                    command.execution_id, (), (), 0, operation["error_time_ms"] or 0.0,
                    False, operation["error"]
                ).to_dict()
            if status == "CANCELLED":
                raise ApplicationError("Query cancelled", type="QueryCancelled", non_retryable=True)
            if status not in ("QUEUED", "RUNNING"):
                raise ApplicationError("Unknown Rust query operation status", non_retryable=True)
            observed = operation["heartbeat_at"]
            if operation["lease_active"] and observed and observed != last_heartbeat:
                self._heartbeat({"operation_id": operation["operation_id"], "heartbeat_at": observed})
                last_heartbeat = observed
            if status == "RUNNING" and not operation["lease_active"]:
                raise ApplicationError("Rust query attempt lost its lease")
            operation = await self._inspect(command)

    async def _inspect(self, command: QueryExecutionCommand) -> dict[str, Any]:
        while True:
            await asyncio.sleep(self._poll_interval)
            try:
                return await self._client.inspect(command)
            except ApplicationError as error:
                if error.non_retryable:
                    raise
            except OSError:
                pass
            # A missing Rust worker supplies no progress. Temporal applies
            # the heartbeat timeout if its execution endpoint stays offline.

    async def _cancel(self, command: QueryExecutionCommand) -> None:
        for attempt in range(2):
            try:
                await self._client.cancel(command)
                return
            except (ApplicationError, OSError) as error:
                if attempt or (isinstance(error, ApplicationError) and error.non_retryable):
                    logger.warning("Could not cancel Rust query operation %s", command.execution_id)
                    return
