"""Native packaging gate. No HTTP server, Docker, or system Python is used by the app.

Pass the *bundled* Rust engine and frozen runtime, not a source Python entrypoint.
"""
import argparse
import json
import os
from pathlib import Path
import sqlite3
from contextlib import closing
import subprocess
import tempfile
import unittest


def round_trip(engine: Path, runtime: Path, root: Path):
    fixture = root / "sales fixture café.sqlite"
    with closing(sqlite3.connect(fixture)) as db, db:
        db.executescript("CREATE TABLE sales (id INTEGER, amount REAL); INSERT INTO sales VALUES (1, 12.5), (2, 7.5), (3, NULL);")
    env = dict(os.environ, PATH="", DBT_SEND_ANONYMOUS_USAGE_STATS="false")
    # Keep stdin open until the response; EOF is the engine's cancellation signal.
    with subprocess.Popen([str(engine), str(root / "workspaces"), str(runtime)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, encoding="utf-8", env=env) as process:
        process.stdin.write(json.dumps({"version": 1, "id": "offline-proof", "fixture": str(fixture)}) + "\n")
        process.stdin.flush()
        # A reader thread lets a hung sidecar fail the test instead of hanging CI.
        import concurrent.futures
        reader = concurrent.futures.ThreadPoolExecutor(max_workers=1)
        response = reader.submit(process.stdout.readline)
        try:
            payload = json.loads(response.result(timeout=150))
        except BaseException:
            process.kill()
            process.wait()
            raise
        finally:
            reader.shutdown(wait=True)
            process.stdin.close()
        process.wait(timeout=10)
        if process.returncode:
            raise AssertionError(process.stderr.read())
    if payload.get("id") != "offline-proof" or "error" in payload:
        runtime_logs = [
            log.read_text(encoding="utf-8", errors="replace")
            for log in (root / "workspaces" / "packaging-proof").glob("*/runtime.log")
        ]
        raise AssertionError("\n".join([str(payload), *runtime_logs]))
    result = payload["result"]
    assert result["imported_rows"] == 3, result
    assert result["total_amount"] == 20.0, result
    assert result["dbt_total_amount"] == 20.0, result
    assert (Path(result["run_directory"]) / "active.duckdb").is_file()
    return result


class ProtocolTests(unittest.TestCase):
    engine = None

    def test_rejects_unknown_protocol_and_stays_alive(self):
        with tempfile.TemporaryDirectory() as directory:
            with subprocess.Popen([str(self.engine), directory, "unused"], stdin=subprocess.PIPE,
                    stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as process:
                try:
                    for request in ({"version": 2, "id": "bad", "fixture": "unused"}, {"version": 1, "id": "bad", "fixture": "unused", "unexpected": True}):
                        process.stdin.write(json.dumps(request) + "\n")
                        process.stdin.flush()
                        self.assertIn("error", json.loads(process.stdout.readline()))
                    process.stdin.close()
                    self.assertEqual(process.wait(timeout=5), 0)
                finally:
                    if process.poll() is None:
                        process.kill()
                        process.wait()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--runtime", type=Path, required=True)
    args = parser.parse_args()
    ProtocolTests.engine = args.engine.resolve(strict=True)
    if not unittest.TextTestRunner().run(unittest.defaultTestLoader.loadTestsFromTestCase(ProtocolTests)).wasSuccessful():
        raise SystemExit(1)
    with tempfile.TemporaryDirectory(prefix="portia desktop café ") as directory:
        result = round_trip(args.engine.resolve(), args.runtime.resolve(strict=True), Path(directory))
        print(json.dumps(result))


if __name__ == "__main__":
    main()
