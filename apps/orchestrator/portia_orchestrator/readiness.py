"""HTTP health, readiness, and Prometheus metrics probe server."""
from __future__ import annotations

import asyncio
import json
import logging
from collections.abc import Awaitable, Callable
from typing import Any

from prometheus_client import CONTENT_TYPE_LATEST, CollectorRegistry, Gauge, generate_latest

logger = logging.getLogger(__name__)


class ReadinessState:
    """Tracks orchestrator lifecycle state and Temporal reachability."""

    def __init__(
        self,
        *,
        task_queue: str,
        namespace: str,
        worker_identity: str,
        registry: CollectorRegistry | None = None,
        health_check: Callable[[], Awaitable[bool]] | None = None,
        health_check_timeout_seconds: float = 2.0,
    ) -> None:
        self.task_queue = task_queue
        self.namespace = namespace
        self.worker_identity = worker_identity
        self.phase = "starting"
        self.reason: str | None = "initializing"
        self._health_check = health_check
        self._health_check_timeout_seconds = health_check_timeout_seconds
        self.registry = registry if registry is not None else CollectorRegistry()
        self.ready_gauge = Gauge(
            "portia_orchestrator_worker_ready",
            "1 when the orchestrator worker is ready to poll Temporal tasks, else 0",
            registry=self.registry,
        )
        self.ready_gauge.set(0.0)

    def set_health_check(self, health_check: Callable[[], Awaitable[bool]] | None) -> None:
        self._health_check = health_check

    def mark_ready(self) -> None:
        self.phase = "ready"
        self.reason = None
        self.ready_gauge.set(1.0)

    def mark_draining(self, reason: str = "shutdown requested") -> None:
        self.phase = "draining"
        self.reason = reason
        self.ready_gauge.set(0.0)

    def mark_failed(self, reason: str) -> None:
        self.phase = "failed"
        self.reason = reason
        self.ready_gauge.set(0.0)

    def mark_starting(self, reason: str = "connecting to Temporal") -> None:
        self.phase = "starting"
        self.reason = reason
        self.ready_gauge.set(0.0)

    async def check_ready(self) -> tuple[bool, dict[str, Any]]:
        payload: dict[str, Any] = {
            "service": "portia-orchestrator",
            "phase": self.phase,
            "task_queue": self.task_queue,
            "namespace": self.namespace,
            "worker_identity": self.worker_identity,
        }
        if self.phase != "ready":
            payload["status"] = "not_ready"
            if self.reason:
                payload["reason"] = self.reason
            self.ready_gauge.set(0.0)
            return False, payload

        if self._health_check is not None:
            try:
                healthy = await asyncio.wait_for(
                    self._health_check(), timeout=self._health_check_timeout_seconds
                )
            except Exception as error:
                payload["status"] = "not_ready"
                payload["reason"] = f"temporal health check failed: {error}"
                self.ready_gauge.set(0.0)
                return False, payload
            if not healthy:
                payload["status"] = "not_ready"
                payload["reason"] = "temporal health check returned unhealthy"
                self.ready_gauge.set(0.0)
                return False, payload

        payload["status"] = "ready"
        self.ready_gauge.set(1.0)
        return True, payload


class ProbeServer:
    """Minimal asyncio HTTP/1.1 probe server for /healthz, /readyz, and /metrics."""

    def __init__(self, state: ReadinessState, *, host: str = "0.0.0.0", port: int = 9101) -> None:
        self._state = state
        self._host = host
        self._port = port
        self._server: asyncio.base_events.Server | None = None

    @property
    def port(self) -> int:
        if self._server is None or not self._server.sockets:
            return self._port
        return int(self._server.sockets[0].getsockname()[1])

    async def start(self) -> None:
        self._server = await asyncio.start_server(self._handle_client, self._host, self._port)
        logger.info(
            "probe server started",
            extra={
                "event": "probe_server_started",
                "host": self._host,
                "port": self.port,
            },
        )

    async def close(self) -> None:
        if self._server is not None:
            self._server.close()
            await self._server.wait_closed()
            self._server = None

    async def _handle_client(
        self, reader: asyncio.StreamReader, writer: asyncio.StreamWriter
    ) -> None:
        try:
            request_line = await asyncio.wait_for(reader.readline(), timeout=5.0)
            if not request_line:
                return
            parts = request_line.decode("latin-1").strip().split(" ")
            method = parts[0] if parts else ""
            raw_path = parts[1] if len(parts) > 1 else "/"
            path = raw_path.split("?", 1)[0]

            while True:
                line = await asyncio.wait_for(reader.readline(), timeout=5.0)
                if not line or line in (b"\r\n", b"\n"):
                    break

            if method not in ("GET", "HEAD"):
                status, content_type, body = (
                    "405 Method Not Allowed",
                    "application/json",
                    json.dumps({"error": "method_not_allowed"}).encode("utf-8"),
                )
            elif path == "/healthz":
                status, content_type, body = (
                    "200 OK",
                    "application/json",
                    json.dumps({"status": "ok", "service": "portia-orchestrator"}).encode("utf-8"),
                )
            elif path == "/readyz":
                ready, payload = await self._state.check_ready()
                status = "200 OK" if ready else "503 Service Unavailable"
                content_type = "application/json"
                body = json.dumps(payload).encode("utf-8")
            elif path == "/metrics":
                status = "200 OK"
                content_type = CONTENT_TYPE_LATEST
                body = generate_latest(self._state.registry)
            else:
                status, content_type, body = (
                    "404 Not Found",
                    "application/json",
                    json.dumps({"error": "not_found"}).encode("utf-8"),
                )

            response_body = b"" if method == "HEAD" else body
            headers = (
                f"HTTP/1.1 {status}\r\n"
                f"Content-Type: {content_type}\r\n"
                f"Content-Length: {len(body)}\r\n"
                "Connection: close\r\n"
                "\r\n"
            ).encode("ascii")
            writer.write(headers + response_body)
            await writer.drain()
        except Exception:
            logger.debug("probe request handling error", exc_info=True)
        finally:
            writer.close()
            try:
                await writer.wait_closed()
            except Exception:
                pass
