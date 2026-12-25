"""Run against a live Portia API. Set RUN_URL_IMPORT_INTEGRATION=1 for worker checks."""

import json
import os
import unittest
import uuid

from urllib.request import Request, urlopen

from integration_support import ApiIntegrationTestCase


class UrlImportApiTests(ApiIntegrationTestCase):
    def path(self):
        return f"/api/workspaces/{self.workspace_id()}/raw/url"

    def test_capability_and_unknown_job(self):
        base = self.path()
        capability = self.request(base + "/capability")
        self.assertIsInstance(capability["enabled"], bool)
        status, _ = self.request_with_status(base + f"/import-jobs/{uuid.uuid4()}")
        self.assertEqual(status, 404)
        if not capability["enabled"]:
            status, _ = self.request_with_status(
                base + "/import-jobs", "POST", {"url": "https://example.com/example.csv"}
            )
            self.assertEqual(status, 503)

    @unittest.skipUnless(os.getenv("RUN_URL_IMPORT_INTEGRATION") == "1", "requires an enabled API and worker")
    def test_worker_rejects_restricted_destination(self):
        base = self.path()
        endpoint = base + "/import-jobs"
        status, _ = self.request_with_status(endpoint, "POST", {"url": "file:///example.csv"})
        self.assertEqual(status, 400)

        source = "http://127.0.0.1/example.csv?fixture=internal-only"
        status, job = self.request_with_status(endpoint, "POST", {"url": source})
        self.assertEqual(status, 202)
        self.assertNotIn("url", job)
        wrong_workspace = f"/api/workspaces/{uuid.uuid4()}/raw/url/import-jobs/{job['id']}"
        self.assertEqual(self.request_with_status(wrong_workspace)[0], 404)
        failure = self.wait_for_status(endpoint + "/" + job["id"], "FAILED")
        self.assertEqual(failure["error_code"], "DESTINATION_BLOCKED")
        self.assertIsNone(failure["raw_asset_id"])
        self.assertNotIn("internal-only", str(failure))

    @unittest.skipUnless(
        os.getenv("URL_IMPORT_CSV_FIXTURE") and os.getenv("URL_IMPORT_ZIP_FIXTURE"),
        "requires approved public CSV and ZIP fixtures pointing to data headed id,label",
    )
    def test_public_fixtures_import_to_lake_and_query(self):
        workspace = self.workspace_id()
        prefix = f"/api/workspaces/{workspace}"
        environment = self.request(prefix + "/environments")[0]["id"]
        for kind in ("CSV", "ZIP"):
            with self.subTest(kind=kind):
                suffix = uuid.uuid4().hex[:12]
                table = f"url_fixture_{suffix}"
                dataset = f"url_fixture_dataset_{suffix}"
                endpoint = prefix + "/raw/url/import-jobs"
                status, job = self.request_with_status(endpoint, "POST", {
                    "url": os.environ[f"URL_IMPORT_{kind}_FIXTURE"],
                    "file_name": f"fixture.{kind.lower()}",
                    "name": table,
                })
                self.assertEqual(status, 202)
                completed = self.wait_for_completion(endpoint + "/" + job["id"])
                asset_id = completed["raw_asset_id"]
                assets = self.request(prefix + "/raw")
                self.assertEqual(next(asset for asset in assets if asset["id"] == asset_id)["source_type"], "URL")
                files = self.request(prefix + f"/raw/{asset_id}/files")
                raw_file = next(file for file in files if file["format"] == "CSV")
                lake = self.request(prefix + "/lake/imports", "POST", {
                    "raw_file_ids": [raw_file["id"]],
                    "table_names": {raw_file["id"]: table},
                })
                lake = self.wait_for_completion(prefix + "/lake/imports/" + lake["id"])
                build = self.request(prefix + "/datasets", "POST", {
                    "name": dataset, "lake_table_ids": lake["created_table_ids"],
                })
                self.wait_for_completion(prefix + "/dataset-jobs/" + build["id"])
                query = self.request(prefix + f"/environments/{environment}/query", "POST", {
                    "sql_text": f'SELECT id, label FROM "{dataset}"."{table}"',
                    "purpose": "EDITOR",
                })
                execution = prefix + "/executions/" + query["id"]
                self.wait_for_completion(execution)
                result = self.request(execution + "/result")
                self.assertEqual(result["rows"], [{"id": 1, "label": "fixture"}])

    @unittest.skipUnless(os.getenv("MCP_API_TOKEN"), "requires a test MCP token")
    def test_mcp_can_read_the_http_job_and_reject_cross_workspace_lookup(self):
        endpoint = self.path() + "/import-jobs"
        status, job = self.request_with_status(
            endpoint, "POST", {"url": "http://127.0.0.1/example.csv"}
        )
        self.assertEqual(status, 202)
        headers = {
            "Authorization": "Bearer " + os.environ["MCP_API_TOKEN"],
            "Content-Type": "application/json",
            "Accept": "application/json, text/event-stream",
            "MCP-Protocol-Version": "2025-03-26",
        }

        def rpc(method, params, request_id=None):
            payload = {"jsonrpc": "2.0", "method": method, "params": params}
            if request_id is not None:
                payload["id"] = request_id
            request = Request(self.api_url + "/mcp", data=json.dumps(payload).encode(), headers=headers)
            with urlopen(request, timeout=10) as response:
                session = response.headers.get("Mcp-Session-Id")
                if session:
                    headers["Mcp-Session-Id"] = session
                if request_id is None:
                    return None
                if response.headers.get_content_type() != "text/event-stream":
                    return json.load(response)
                event_data = []
                for line in response:
                    if line.startswith(b"data:"):
                        event_data.append(line[5:].strip())
                    elif not line.strip():
                        event = b"\n".join(event_data).strip()
                        event_data.clear()
                        if event:
                            message = json.loads(event)
                            if message.get("id") == request_id:
                                return message
                self.fail("MCP returned no matching response")

        initialized = rpc("initialize", {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": {"name": "url-import-contract-test", "version": "1"},
        }, 1)
        self.assertIn("result", initialized)
        headers["MCP-Protocol-Version"] = initialized["result"]["protocolVersion"]
        rpc("notifications/initialized", {})
        tools = rpc("tools/list", {}, 2)["result"]["tools"]
        self.assertTrue({"import_url", "get_url_import_status"}.issubset({tool["name"] for tool in tools}))
        response = rpc("tools/call", {"name": "get_url_import_status", "arguments": {
            "workspace_id": job["workspace_id"], "job_id": job["id"],
        }}, 3)
        self.assertEqual(response["result"]["structuredContent"]["id"], job["id"])
        missing = rpc("tools/call", {"name": "get_url_import_status", "arguments": {
            "workspace_id": str(uuid.uuid4()), "job_id": job["id"],
        }}, 4)
        self.assertTrue("error" in missing or missing["result"].get("isError"))
        submitted = rpc("tools/call", {"name": "import_url", "arguments": {
            "workspace_id": job["workspace_id"],
            "url": "http://127.0.0.1/mcp-example.csv",
        }}, 5)["result"]["structuredContent"]
        self.assertEqual(self.request(endpoint + "/" + submitted["id"])["id"], submitted["id"])




if __name__ == "__main__":
    unittest.main()
