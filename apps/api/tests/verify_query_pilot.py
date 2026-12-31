#!/usr/bin/env python3
"""Check HTTP and MCP query parity against a local test Compose stack.

Set QUERY_PILOT_WORKSPACE_ID, QUERY_PILOT_ENVIRONMENT_ID, MCP_API_TOKEN,
and QUERY_PILOT_ORCHESTRATOR (rust or python). Run once per route.
"""
from __future__ import annotations

import http.client
import json
import math
import os
import time
import unittest
from datetime import datetime
from urllib.error import URLError
from urllib.parse import urlsplit
from urllib.request import Request, urlopen
from uuid import UUID, uuid4

from integration_support import ApiIntegrationTestCase


LONG_QUERY = "SELECT sum(sin(i)) FROM range(10000000000) AS t(i)"


class QueryPilotDatabaseTestCase(ApiIntegrationTestCase):
    def sql(self, statement):
        return self.compose(
            "exec", "-T", "postgres", "sh", "-c",
            'exec psql -XqAt -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"',
            input=statement,
        ).strip()


class QueryPilotTests(QueryPilotDatabaseTestCase):
    @classmethod
    def setUpClass(cls):
        names = (
            "QUERY_PILOT_WORKSPACE_ID",
            "QUERY_PILOT_ENVIRONMENT_ID",
            "MCP_API_TOKEN",
            "QUERY_PILOT_ORCHESTRATOR",
        )
        missing = [name for name in names if not os.environ.get(name)]
        if missing:
            raise unittest.SkipTest(f"Set {', '.join(missing)} to run against a test stack")
        workspace, environment, cls.token, cls.orchestrator = (
            os.environ[name] for name in names
        )
        cls.workspace, cls.environment = str(UUID(workspace)), str(UUID(environment))
        if cls.orchestrator not in {"rust", "python"}:
            raise ValueError("QUERY_PILOT_ORCHESTRATOR must be rust or python")

    def setUp(self):
        self.headers = {
            "Authorization": f"Bearer {self.token}",
            "Content-Type": "application/json",
            "Accept": "application/json, text/event-stream",
        }
        self.initialize_mcp({})

    def initialize_mcp(self, capabilities):
        self.headers.pop("Mcp-Session-Id", None)
        self.headers.pop("MCP-Protocol-Version", None)
        initialized = self.rpc("initialize", {
            "protocolVersion": "2025-11-25",
            "capabilities": capabilities,
            "clientInfo": {"name": "query-pilot-verifier", "version": "1"},
        }, 1)
        self.headers["MCP-Protocol-Version"] = initialized["protocolVersion"]
        self.rpc("notifications/initialized", {})

    def rpc(self, method, params, request_id=None):
        payload = {"jsonrpc": "2.0", "method": method, "params": params}
        if request_id is not None:
            payload["id"] = request_id
        request = Request(
            self.api_url + "/mcp", data=json.dumps(payload).encode(), headers=self.headers,
        )
        with urlopen(request, timeout=65) as response:
            session = response.headers.get("Mcp-Session-Id")
            if session:
                self.headers["Mcp-Session-Id"] = session
            if request_id is None:
                return None
            if response.headers.get_content_type() != "text/event-stream":
                message = json.load(response)
            else:
                message = self.read_mcp_event(response, request_id)
        self.assertEqual(message.get("id"), request_id)
        self.assertIn("result", message, message)
        return message["result"]

    def read_mcp_event(self, response, request_id):
        data = []
        for line in response:
            if line.startswith(b"data:"):
                data.append(line[5:].rstrip(b"\r\n").removeprefix(b" "))
            elif not line.strip() and data:
                payload = b"\n".join(data).strip()
                data.clear()
                if payload:
                    message = json.loads(payload)
                    if message.get("id") == request_id:
                        return message
        self.fail("MCP response stream ended without the expected reply")

    def execution_path(self, execution_id):
        return f"/api/workspaces/{self.workspace}/executions/{UUID(execution_id)}"

    def assert_route(self, execution_id):
        execution_id = UUID(execution_id)
        row = self.sql(f"""
            SELECT orchestrator || '|' || workflow_id
            FROM workflow_dispatch_outbox
            WHERE task_kind = 'query_execution' AND task_id = '{execution_id}'
              AND workspace_id = '{self.workspace}';
        """)
        self.assertEqual(
            row, f"{self.orchestrator}|query-execution-{execution_id}",
            f"Unexpected persisted route for execution {execution_id}",
        )

    def submit_http(self, sql):
        status, job = self.request_with_status(
            f"/api/workspaces/{self.workspace}/environments/{self.environment}/query",
            "POST", {"sql_text": sql},
        )
        self.assertEqual(status, 202, job)
        self.assert_route(job["id"])
        return self.execution_path(job["id"])

    def mcp_query(self, sql):
        return {
            "name": "execute_sql",
            "arguments": {
                "workspace_id": self.workspace,
                "environment_id": self.environment,
                "sql": sql,
            },
        }

    def execute_mcp(self, sql):
        response = self.rpc("tools/call", self.mcp_query(sql), 2)
        content = response["structuredContent"]
        self.assert_route(content["executionId"])
        return response, content, self.execution_path(content["executionId"])

    def test_read_only_query_result_matches(self):
        sql = "SELECT 42 AS answer"
        http_path = self.submit_http(sql)
        self.wait_for_completion(http_path)
        http_result = self.request(http_path + "/result")
        response, mcp, mcp_path = self.execute_mcp(sql)
        self.assertFalse(response.get("isError"), response)
        self.assertEqual(mcp["workspaceId"], self.workspace)
        self.assertNotEqual(http_path, mcp_path)
        self.assertEqual(self.request(mcp_path)["status"], "COMPLETED")
        for key in ("columns", "rows", "rowCount", "truncated"):
            self.assertEqual(mcp["result"][key], http_result[key], key)
        self.assertEqual(http_result["columns"], ["answer"])
        self.assertEqual(http_result["rows"], [{"answer": 42}])
        self.assertEqual(http_result["rowCount"], 1)
        self.assertFalse(http_result["truncated"])

    def test_read_only_query_error_matches(self):
        sql = "SELECT missing_column FROM (SELECT 42 AS answer) AS pilot"
        http_path = self.submit_http(sql)
        self.wait_for_status(http_path, "FAILED")
        status, http_error = self.request_with_status(http_path + "/result")
        self.assertEqual(status, 409, http_error)
        response, mcp, mcp_path = self.execute_mcp(sql)
        self.assertTrue(response.get("isError"), response)
        self.assertEqual(self.request(mcp_path)["status"], "FAILED")
        self.assertEqual(mcp["status"], http_error["status"])
        self.assertTrue(http_error["error"])
        self.assertEqual(mcp["error"], http_error["error"])

    def test_result_limit_matches(self):
        sql = "SELECT i FROM range(1001) AS t(i) ORDER BY i"
        path = self.submit_http(sql)
        self.wait_for_completion(path)
        result = self.request(path + "/result")
        _, mcp, _ = self.execute_mcp(sql)
        self.assertEqual(result["rowCount"], 1000)
        self.assertTrue(result["truncated"])
        self.assertEqual(mcp["result"]["rows"], result["rows"])
        self.assertTrue(mcp["result"]["truncated"])

    def find_execution(self, sql):
        for _ in range(self.poll_attempts):
            jobs = self.request(f"/api/workspaces/{self.workspace}/executions")
            for job in jobs:
                if job["sql_text"] == sql:
                    return job["id"]
            time.sleep(self.poll_seconds)
        self.fail("The query was not accepted")

    def read_execution_event(self, stream, execution_id, expected):
        fields = {}
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            line = stream.readline()
            if not line:
                break
            if not line.strip():
                if fields.get("id") == execution_id and fields.get("event") == expected.lower():
                    return json.loads(fields["data"])
                fields.clear()
            elif not line.startswith(b":"):
                key, _, value = line.decode().partition(":")
                fields[key] = value.strip()
        self.fail(f"No {expected} event for execution {execution_id}")

    def test_mcp_cancel_is_visible_on_http_progress_stream(self):
        self.initialize_mcp({"extensions": {"io.modelcontextprotocol/tasks": {}}})
        sql = f"{LONG_QUERY} /* {uuid4()} */"
        endpoint = f"{self.api_url}/api/workspaces/{self.workspace}/executions/events"
        with urlopen(Request(endpoint, headers={"Accept": "text/event-stream"}), timeout=20) as events:
            response = self.rpc("tools/call", self.mcp_query(sql), 2)
            task_id = response["taskId"]
            execution = self.find_execution(sql)
            path = self.execution_path(execution)
            try:
                self.assert_route(execution)
                self.assertEqual(self.read_execution_event(events, execution, "RUNNING")["id"], execution)
                self.rpc("tasks/cancel", {"taskId": task_id}, 3)
                self.wait_for_status(path, "CANCELLED")
                status, result = self.request_with_status(path + "/result")
                self.assertEqual(status, 409, result)
                self.assertEqual(result, {"status": "CANCELLED", "error": "Query cancelled"})
                self.assertEqual(self.read_execution_event(events, execution, "CANCELLED")["id"], execution)
            finally:
                self.request(path + "/cancel", "POST")

    def test_client_disconnect_leaves_query_durable(self):
        # A synchronous MCP caller can disappear while the accepted job runs.
        sql = (
            "SELECT count(*) AS disconnected FROM range(100000000) AS t(i) "
            f"WHERE sin(i) >= -1 /* {uuid4()} */"
        )
        url = urlsplit(self.api_url)
        connect = http.client.HTTPSConnection if url.scheme == "https" else http.client.HTTPConnection
        connection = connect(url.hostname, url.port, timeout=10)
        try:
            connection.request("POST", url.path.rstrip("/") + "/mcp", json.dumps({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": self.mcp_query(sql),
            }), self.headers)
            execution = self.find_execution(sql)
            self.assertIn(
                self.request(self.execution_path(execution))["status"], {"QUEUED", "RUNNING"},
                "Expected the query to be active at client disconnect",
            )
        finally:
            connection.close()
        self.assert_route(execution)
        path = self.execution_path(execution)
        self.wait_for_completion(path)
        self.assertEqual(self.request(path + "/result")["rows"], [{"disconnected": 100000000}])

    def test_measure_p95(self):
        count = int(os.environ.get("QUERY_PILOT_LATENCY_SAMPLES", "0"))
        if count == 0:
            self.skipTest("Set QUERY_PILOT_LATENCY_SAMPLES to collect latency")
        self.assertGreaterEqual(count, 20)
        for surface in ("HTTP", "MCP"):
            durations = []
            for _ in range(count):
                sql = "SELECT 42 AS answer"
                if surface == "HTTP":
                    path = self.submit_http(sql)
                else:
                    _, _, path = self.execute_mcp(sql)
                record = self.wait_for_completion(path)
                started = datetime.fromisoformat(record["executed_at"])
                completed = datetime.fromisoformat(record["completed_at"])
                durations.append((completed - started).total_seconds() * 1000)
            p95 = sorted(durations)[math.ceil(0.95 * count) - 1]
            print(f"{self.orchestrator} {surface} p95 accepted-to-completed: {p95:.2f} ms (n={count})")


@unittest.skipUnless(os.environ.get("QUERY_PILOT_DISRUPTION_TESTS") == "1",
                     "Requires an isolated Compose test project")
class QueryPilotDisruptionTests(QueryPilotDatabaseTestCase):
    @classmethod
    def setUpClass(cls):
        if not os.environ.get("COMPOSE_PROJECT_NAME"):
            raise unittest.SkipTest("Select an isolated Compose project with COMPOSE_PROJECT_NAME")
        cls.workspace = str(UUID(os.environ["QUERY_PILOT_WORKSPACE_ID"]))
        cls.environment = str(UUID(os.environ["QUERY_PILOT_ENVIRONMENT_ID"]))

    def submit(self, sql, orchestrator):
        status, job = self.request_with_status(
            f"/api/workspaces/{self.workspace}/environments/{self.environment}/query",
            "POST", {"sql_text": sql},
        )
        self.assertEqual(status, 202, job)
        execution = UUID(job["id"])
        self.assertEqual(self.dispatch_entry(execution, "orchestrator"), orchestrator)
        return execution

    def dispatch_entry(self, execution, column):
        return self.sql(f"""
            SELECT {column} FROM workflow_dispatch_outbox
            WHERE task_kind = 'query_execution' AND task_id = '{execution}'
              AND workspace_id = '{self.workspace}';
        """)

    def path(self, execution):
        return f"/api/workspaces/{self.workspace}/executions/{execution}"

    def wait_for_replacement_attempt(self, execution, original):
        for _ in range(self.poll_attempts):
            current = self.operation_attempt(execution)
            if current and current != original:
                return
            time.sleep(self.poll_seconds)
        self.fail("Rust execution was not reclaimed under the original query ID")

    def operation_attempt(self, execution):
        return self.sql(
            f"SELECT operation_attempt FROM query_executions WHERE id = '{execution}';",
        )

    def cancel(self, execution):
        self.request(self.path(execution) + "/cancel", "POST")
        self.wait_for_status(self.path(execution), "CANCELLED")

    def test_cancel_before_dispatch(self):
        self.compose("stop", "orchestrator")
        try:
            execution = self.submit("SELECT 42", "python")
            self.cancel(execution)
        finally:
            self.compose("start", "orchestrator")
        for _ in range(self.poll_attempts):
            if self.dispatch_entry(execution, "status") == "ACKNOWLEDGED":
                break
            time.sleep(self.poll_seconds)
        else:
            self.fail("Dispatcher did not settle the cancelled outbox row")
        self.assertEqual(self.dispatch_entry(execution, "temporal_run_id"), "")

    def test_worker_loss_retries_original_execution(self):
        execution = self.submit(LONG_QUERY, "python")
        try:
            self.wait_for_status(self.path(execution), "RUNNING")
            original = self.operation_attempt(execution)
            self.assertTrue(original)
            for _ in range(self.poll_attempts):
                run_id = self.dispatch_entry(execution, "temporal_run_id")
                if run_id:
                    break
                time.sleep(self.poll_seconds)
            else:
                self.fail("Dispatcher did not record the Temporal run ID")
            try:
                self.compose("kill", "-s", "SIGKILL", "worker")
            finally:
                self.compose("start", "worker")
            self.wait_for_replacement_attempt(execution, original)
            self.assertEqual(self.dispatch_entry(execution, "temporal_run_id"), run_id)
        finally:
            self.cancel(execution)

    def wait_for_api(self):
        for _ in range(self.poll_attempts):
            try:
                with urlopen(self.api_url + "/api/workspaces", timeout=2) as response:
                    if isinstance(json.load(response), list):
                        return
            except (URLError, TimeoutError):
                pass
            time.sleep(self.poll_seconds)
        self.fail("API did not become ready after reconfiguration")

    def test_rollback_while_python_query_runs(self):
        execution = self.submit(LONG_QUERY, "python")
        try:
            self.wait_for_status(self.path(execution), "RUNNING")
            self.compose("up", "-d", "--wait", "--no-deps", "api", env={
                "WORKFLOW_PYTHON_TASK_KINDS": "",
                "WORKFLOW_PYTHON_WORKSPACE_IDS": "",
            })
            self.wait_for_api()
            follow_up = self.submit("SELECT 42", "rust")
            self.assertEqual(self.request(self.path(execution))["status"], "RUNNING")
            self.assertEqual(self.dispatch_entry(execution, "orchestrator"), "python")
            self.wait_for_completion(self.path(follow_up))
            self.cancel(execution)
        finally:
            try:
                self.request(self.path(execution) + "/cancel", "POST")
            finally:
                self.compose("up", "-d", "--wait", "--no-deps", "api", env={
                    "WORKFLOW_PYTHON_TASK_KINDS": "query_execution",
                    "WORKFLOW_PYTHON_WORKSPACE_IDS": self.workspace,
                })


if __name__ == "__main__":
    unittest.main()
