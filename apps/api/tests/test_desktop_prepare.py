"""Verify desktop build preparation concurrency and extension caching without compiling native artifacts."""
import gzip
import hashlib
import io
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import threading
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "desktop/scripts"))
import extensions
import prepare


class PrepareScriptTests(unittest.TestCase):
    def test_prepare_runs_runtime_engine_and_resources_concurrently(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            desktop = root / "apps/desktop"
            stale_runtime = desktop / "src-tauri/resources/runtime/stale.txt"
            stale_runtime.parent.mkdir(parents=True)
            stale_runtime.write_text("stale")

            started = threading.Barrier(3, timeout=5)
            commands = []
            lock = threading.Lock()

            def fake_run(cmd, **kwargs):
                with lock:
                    commands.append(cmd)
                if "PyInstaller" in cmd:
                    started.wait()
                    out = desktop / "python/dist/portia-dbt-runtime"
                    out.mkdir(parents=True, exist_ok=True)
                    (out / "portia-dbt-runtime").write_text("frozen")
                    return subprocess.CompletedProcess(cmd, 0, stdout="pyinstaller ok\n", stderr="")
                if cmd[:2] == ["cargo", "build"]:
                    started.wait()
                    bin_path = desktop / "engine/target/release/portia-desktop-engine"
                    bin_path.parent.mkdir(parents=True, exist_ok=True)
                    bin_path.write_text("engine")
                    return subprocess.CompletedProcess(cmd, 0)
                raise AssertionError(f"Unexpected command: {cmd}")

            def fake_extensions(repo_root, target, destination):
                started.wait()
                destination.mkdir(parents=True, exist_ok=True)
                (destination / "ducklake.duckdb_extension").write_bytes(b"ext")

            with patch.object(prepare, "ROOT", root), patch.object(
                prepare, "DESKTOP", desktop
            ), patch.object(
                prepare.sys, "argv", ["prepare.py", "--target", "aarch64-apple-darwin"]
            ), patch.object(
                prepare.sys, "version_info", (3, 12, 12)
            ), patch.object(
                prepare.sys, "platform", "darwin"
            ), patch.object(
                prepare.subprocess, "check_output", return_value="host: aarch64-apple-darwin\n"
            ), patch.object(
                prepare.subprocess, "run", side_effect=fake_run
            ), patch.object(
                prepare, "prepare_extensions", side_effect=fake_extensions
            ):
                prepare.prepare()

            self.assertEqual(len(commands), 2)
            self.assertFalse(stale_runtime.exists())
            self.assertEqual(
                (desktop / "src-tauri/resources/runtime/portia-dbt-runtime").read_text(),
                "frozen",
            )
            self.assertEqual(
                (desktop / "src-tauri/binaries/portia-desktop-engine-aarch64-apple-darwin").read_text(),
                "engine",
            )
            self.assertEqual(
                (desktop / "src-tauri/resources/extensions/ducklake.duckdb_extension").read_bytes(),
                b"ext",
            )
            with sqlite3.connect(desktop / "src-tauri/resources/proof.sqlite") as db:
                rows = db.execute("SELECT id, amount FROM sales ORDER BY id").fetchall()
            self.assertEqual(rows, [(1, 12.5), (2, 7.5), (3, None)])

    def test_prepare_extensions_skips_download_when_checksum_matches(self):
        payload = b"ducklake-binary"
        compressed = gzip.compress(payload)
        lock_doc = {
            "platforms": {
                "osx_arm64": {
                    "url": "https://example.invalid/ducklake.duckdb_extension.gz",
                    "archive_sha256": hashlib.sha256(compressed).hexdigest(),
                    "sha256": hashlib.sha256(payload).hexdigest(),
                }
            }
        }
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            lock_path = root / "crates/engine/resources/duckdb-extensions.lock.json"
            lock_path.parent.mkdir(parents=True)
            lock_path.write_text(json.dumps(lock_doc))
            dest = root / "extensions"

            with patch.object(
                extensions.urllib.request, "urlopen", side_effect=lambda *_, **__: io.BytesIO(compressed)
            ) as urlopen:
                extensions.prepare_extensions(root, "aarch64-apple-darwin", dest)
                self.assertEqual(urlopen.call_count, 1)
                self.assertEqual((dest / "ducklake.duckdb_extension").read_bytes(), payload)

                # Second call finds matching sha256 and skips network download.
                extensions.prepare_extensions(root, "aarch64-apple-darwin", dest)
                self.assertEqual(urlopen.call_count, 1)

                # Corrupting the cached file triggers a fresh download.
                (dest / "ducklake.duckdb_extension").write_bytes(b"corrupt")
                extensions.prepare_extensions(root, "aarch64-apple-darwin", dest)
                self.assertEqual(urlopen.call_count, 2)
                self.assertEqual((dest / "ducklake.duckdb_extension").read_bytes(), payload)


if __name__ == "__main__":
    unittest.main()
