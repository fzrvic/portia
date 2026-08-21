"""Shared, dependency-free helpers for API Compose integration tests."""
from __future__ import annotations

import json
import os
import subprocess
import time
import unittest
import uuid
from pathlib import Path
from typing import Any
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parents[3]


class ApiIntegrationTestCase(unittest.TestCase):
    """HTTP and Compose boundary for API acceptance tests."""

    api_url = os.environ.get("API_URL", "http://localhost:4000").rstrip("/")
    poll_seconds = float(os.environ.get("POLL_SECONDS", "1"))
    poll_attempts = int(os.environ.get("POLL_ATTEMPTS", "180"))

    def request(self, path: str, method: str = "GET", payload: Any | None = None) -> Any:
        data = None if payload is None else json.dumps(payload).encode()
        request = Request(f"{self.api_url}{path}", data=data, method=method, headers={"Content-Type": "application/json"} if data else {})
        try:
            with urlopen(request, timeout=30) as response:
                return json.loads(response.read())
        except (HTTPError, URLError, json.JSONDecodeError) as error:
            self.fail(f"{method} {path} failed: {error}")

    def request_with_status(self, path: str, method: str = "GET", payload: Any | None = None) -> tuple[int, Any]:
        """Return an API response including expected non-success statuses."""
        data = None if payload is None else json.dumps(payload).encode()
        request = Request(f"{self.api_url}{path}", data=data, method=method, headers={"Content-Type": "application/json"} if data else {})
        try:
            with urlopen(request, timeout=30) as response:
                return response.status, json.loads(response.read())
        except HTTPError as error:
            with error:
                body = error.read()
            try:
                return error.code, json.loads(body)
            except json.JSONDecodeError:
                return error.code, body.decode(errors="replace")
        except (URLError, json.JSONDecodeError) as error:
            self.fail(f"{method} {path} failed: {error}")

    def upload(self, path: str, file_path: Path, fields: dict[str, str]) -> Any:
        """Send one file plus text fields without requiring curl or requests."""
        boundary = f"----learnsql-{uuid.uuid4().hex}"
        chunks: list[bytes] = []
        for name, value in fields.items():
            chunks.extend((f"--{boundary}\r\n".encode(), f'Content-Disposition: form-data; name="{name}"\r\n\r\n{value}\r\n'.encode()))
        chunks.extend((f"--{boundary}\r\n".encode(), f'Content-Disposition: form-data; name="file"; filename="{file_path.name}"\r\n'.encode(), b"Content-Type: text/csv\r\n\r\n", file_path.read_bytes(), b"\r\n", f"--{boundary}--\r\n".encode()))
        request = Request(f"{self.api_url}{path}", data=b"".join(chunks), method="POST", headers={"Content-Type": f"multipart/form-data; boundary={boundary}"})
        try:
            with urlopen(request, timeout=30) as response:
                return json.loads(response.read())
        except (HTTPError, URLError, json.JSONDecodeError) as error:
            self.fail(f"POST {path} upload failed: {error}")

    def wait_for_status(self, path: str, expected: str) -> dict[str, Any]:
        last: dict[str, Any] | None = None
        for _ in range(self.poll_attempts):
            last = self.request(path)
            status = last.get("status")
            if status == expected:
                return last
            if status in {"COMPLETED", "FAILED", "CANCELLED"}:
                self.fail(f"Expected {expected} at {path}, got {status}: {last.get('error_message')}")
            time.sleep(self.poll_seconds)
        self.fail(f"Timed out waiting for {expected} at {path}; last response: {last}")

    def wait_for_completion(self, path: str) -> dict[str, Any]:
        return self.wait_for_status(path, "COMPLETED")

    def compose(self, *arguments: str, input: str | None = None, env: dict[str, str] | None = None) -> str:
        command = ["docker", "compose", *arguments]
        result = subprocess.run(command, cwd=ROOT, input=input, text=True, capture_output=True, env=os.environ | (env or {}))
        if result.returncode:
            self.fail(f"{' '.join(command)} failed ({result.returncode}):\n{result.stderr or result.stdout}")
        return result.stdout

    def workspace_id(self) -> str:
        workspaces = self.request("/api/workspaces")
        self.assertTrue(workspaces, "the API returned no workspace")
        return workspaces[0]["id"]
