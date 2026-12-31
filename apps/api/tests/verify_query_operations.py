"""Private Rust execution API checks against a running worker and a test database.

Set RUST_EXECUTION_URL, RUST_EXECUTION_TOKEN, DATABASE_URL, and
QUERY_OPERATION_TEST_DB (an existing DuckDB file in the worker's filesystem).
Run with python3 apps/api/tests/verify_query_operations.py.
"""
from __future__ import annotations

import concurrent.futures
import http.client
import json
import os
import subprocess
import time
import unittest
import uuid
from urllib.parse import parse_qs, unquote, urlsplit


class QueryOperationsTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        required = ("RUST_EXECUTION_TOKEN", "DATABASE_URL", "QUERY_OPERATION_TEST_DB")
        if not all(os.environ.get(key) for key in required):
            raise unittest.SkipTest(f"Set {', '.join(required)} to run against a test worker")
        cls.url = urlsplit(os.environ.get("RUST_EXECUTION_URL", "http://127.0.0.1:4001"))
        cls.token = os.environ["RUST_EXECUTION_TOKEN"]
        cls.db_path = os.environ["QUERY_OPERATION_TEST_DB"]
        database = urlsplit(os.environ["DATABASE_URL"])
        cls.psql_env = {
            **os.environ,
            "PGHOST": database.hostname or "localhost",
            "PGPORT": str(database.port or 5432),
            "PGUSER": unquote(database.username or ""),
            "PGPASSWORD": unquote(database.password or ""),
            "PGDATABASE": unquote(database.path.lstrip("/")),
        }
        sslmode = parse_qs(database.query).get("sslmode")
        if sslmode:
            cls.psql_env["PGSSLMODE"] = sslmode[0]

    def sql(self, statement):
        result = subprocess.run(
            ["psql", "-XqAt", "-v", "ON_ERROR_STOP=1"],
            env=self.psql_env, input=statement, text=True, capture_output=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout.strip()

    def setUp(self):
        self.user, self.workspace, self.other_workspace = (uuid.uuid4() for _ in range(3))
        self.sql(f"""
            INSERT INTO users (id, email, name) VALUES ('{self.user}', '{self.user}@example.org', 'test');
            INSERT INTO workspaces (id, user_id, name, slug)
            VALUES ('{self.workspace}', '{self.user}', 'test', 'test-{self.workspace}'),
                   ('{self.other_workspace}', '{self.user}', 'test', 'test-{self.other_workspace}');
        """)
        self.addCleanup(self.sql, f"DELETE FROM users WHERE id = '{self.user}'")

    def seed(self, sql="SELECT 42 AS answer", *, python=True):
        operation = uuid.uuid4()
        route = ("python", "portia-jobs-py-v1") if python else ("rust", "portia-jobs")
        command = {
            "execution_id": str(operation), "workspace_id": str(self.workspace),
            "environment_provider": "DUCKDB", "environment_db_path": self.db_path,
            "sql_text": sql, "purpose": "EDITOR",
        }
        quoted = json.dumps(command).replace("'", "''")
        self.sql(f"""
            INSERT INTO query_executions
                (id, workspace_id, sql_text, status, environment_provider, environment_db_path)
            SELECT '{operation}', '{self.workspace}', command->>'sql_text', 'QUEUED',
                   command->>'environment_provider', command->>'environment_db_path'
            FROM (VALUES ('{quoted}'::jsonb)) AS accepted(command);
            INSERT INTO workflow_dispatch_outbox
                (task_kind, task_id, workspace_id, workflow_id, command_payload, orchestrator, task_queue, status)
            VALUES ('query_execution', '{operation}', '{self.workspace}', 'query-execution-{operation}',
                    '{quoted}'::jsonb, '{route[0]}', '{route[1]}', 'DISPATCHED');
        """)
        return operation, {"command_version": 1, "command": command}

    def request(self, operation, method="GET", body=None, *, workspace=None, auth=True, drop=False):
        headers = {"Content-Type": "application/json"}
        if auth:
            headers["Authorization"] = f"Bearer {self.token}"
        connection_type = (
            http.client.HTTPSConnection if self.url.scheme == "https" else http.client.HTTPConnection
        )
        connection = connection_type(self.url.hostname, self.url.port, timeout=5)
        try:
            connection.request(
                method,
                f"/internal/v1/workspaces/{workspace or self.workspace}/queries/{operation}",
                json.dumps(body) if body is not None else None,
                headers,
            )
            response = connection.getresponse()
            if drop:
                self.assertEqual(response.status, 200)
                return
            payload = response.read()
            return response.status, json.loads(payload) if response.status == 200 else payload
        finally:
            connection.close()

    def wait_for(self, operation, predicate):
        deadline = time.monotonic() + 12
        while time.monotonic() < deadline:
            code, payload = self.request(operation)
            self.assertEqual(code, 200, payload)
            if predicate(payload):
                return payload
            time.sleep(0.1)
        self.fail(f"Operation {operation} did not reach the expected state")

    def test_retries_recover_a_committed_result(self):
        operation, body = self.seed()
        self.request(operation, "POST", body, drop=True)
        terminal = self.wait_for(operation, lambda value: value["status"] == "COMPLETED")
        self.assertEqual(terminal["result"]["rows"], [{"answer": 42}])
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            replies = list(pool.map(lambda _: self.request(operation, "POST", body), range(4)))
        self.assertEqual(replies, [(200, terminal)] * 4)

    def test_authentication_workspace_route_and_command_scope(self):
        operation, body = self.seed()
        for method in ("GET", "POST", "DELETE"):
            data = body if method == "POST" else None
            self.assertEqual(self.request(operation, method, data, auth=False)[0], 401)
            self.assertEqual(
                self.request(operation, method, data, workspace=self.other_workspace)[0], 404
            )
        body["command"]["sql_text"] = "SELECT 0"
        self.assertEqual(self.request(operation, "POST", body)[0], 409)
        legacy, legacy_body = self.seed(python=False)
        self.assertEqual(self.request(legacy, "POST", legacy_body)[0], 404)
        self.assertEqual(self.request(operation)[1]["status"], "QUEUED")

    def test_cancelled_running_query_cannot_publish(self):
        # Fill both query permits, then verify that cancellation frees capacity.
        running = []
        for _ in range(2):
            operation, body = self.seed("SELECT sum(sin(i)) FROM range(10000000000) AS t(i)")
            code, first = self.request(operation, "POST", body)
            self.assertEqual(code, 200)
            running.append((operation, body, first["heartbeat_at"]))
        for operation, body, first_pulse in running:
            self.wait_for(operation, lambda value: value["heartbeat_at"] != first_pulse)
            code, cancelled = self.request(operation, "DELETE")
            self.assertEqual(code, 200)
            self.assertEqual(cancelled["status"], "CANCELLED")
            self.assertFalse(cancelled["lease_active"])
            self.assertIsNone(cancelled["result"])
            self.assertEqual(self.request(operation, "POST", body), (200, cancelled))

        follow_up, body = self.seed()
        self.assertEqual(self.request(follow_up, "POST", body)[0], 200)
        self.wait_for(follow_up, lambda value: value["status"] == "COMPLETED")

    def test_submit_reclaims_an_expired_attempt(self):
        operation, body = self.seed()
        self.sql(f"""
            UPDATE query_executions SET status = 'RUNNING', operation_attempt = gen_random_uuid(),
                operation_heartbeat_at = now() - interval '10 seconds',
                operation_lease_until = now() - interval '2 seconds' WHERE id = '{operation}';
        """)
        self.assertFalse(self.request(operation)[1]["lease_active"])
        self.assertEqual(self.request(operation, "POST", body)[0], 200)
        completed = self.wait_for(operation, lambda value: value["status"] == "COMPLETED")
        self.assertEqual(completed["result"]["rows"], [{"answer": 42}])


if __name__ == "__main__":
    unittest.main()
