import asyncio
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import AsyncMock, patch
from uuid import UUID

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from lake_catalog import DuckDbLakeInputStager
from object_storage import S3ArtifactPublisher, S3RevisionHydrator
from run_worktree import TemporaryWorktreeFactory
from runner_contracts import RunRequest, RunnerExecutionError
from runner_limits import LimitedDbtProcessRunner, run_limited_process
from runner_ports import MaterializationArtifacts


RUN_ID = UUID("34e3ff74-04e5-4ab4-b920-60ccebc28c70")


def request() -> RunRequest:
    return RunRequest(RUN_ID, RUN_ID, RUN_ID, RUN_ID, RUN_ID, "orders", [])


def platform_packages(root: Path) -> Path:
    platform = root / "platform"
    (platform / "dbt_packages" / "dbt_utils").mkdir(parents=True, exist_ok=True)
    (platform / "packages.yml").write_text("packages: []")
    (platform / "package-lock.yml").write_text("packages: []")
    return platform


class FakeS3Client:
    def __init__(self, keys=(), fail_upload=False):
        self.keys = list(keys)
        self.fail_upload = fail_upload
        self.downloads = []
        self.uploads = []

    def list_objects_v2(self, *, Bucket, Prefix):
        return {"Contents": [{"Key": key} for key in self.keys]}

    def download_file(self, bucket, key, target):
        self.downloads.append((bucket, key, target))
        Path(target).write_text("select 1")

    def upload_file(self, path, bucket, key):
        self.uploads.append((path, bucket, key))
        if self.fail_upload:
            raise RuntimeError("upload failed")


class ObjectStorageAdapterTests(unittest.TestCase):
    def test_revision_hydrator_fails_closed_for_missing_and_unsafe_objects(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            hydrator = S3RevisionHydrator(
                FakeS3Client(), "bucket", platform_packages(root)
            )
            with self.assertRaisesRegex(RunnerExecutionError, "was not found"):
                hydrator.hydrate(request(), root / "missing")

            prefix = f"dbt/projects/{RUN_ID}/{RUN_ID}/revisions/{RUN_ID}/"
            unsafe = S3RevisionHydrator(
                FakeS3Client([prefix + "../escape.sql"]),
                "bucket",
                platform_packages(root),
            )
            worktree = root / "worktree"
            worktree.mkdir()
            with self.assertRaisesRegex(RunnerExecutionError, "unsafe object key"):
                unsafe.hydrate(request(), worktree)

    def test_revision_hydrator_keeps_models_and_installs_platform_files(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            prefix = f"dbt/projects/{RUN_ID}/{RUN_ID}/revisions/{RUN_ID}/"
            client = FakeS3Client([prefix + "models/orders.sql"])
            worktree = root / "worktree"
            worktree.mkdir()
            S3RevisionHydrator(
                client, "bucket", platform_packages(root)
            ).hydrate(request(), worktree)
            self.assertTrue((worktree / "models" / "orders.sql").is_file())
            self.assertTrue((worktree / "dbt_project.yml").is_file())
            self.assertTrue((worktree / "package-lock.yml").is_file())

    def test_publisher_uses_the_stable_run_keys_and_propagates_failure(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            paths = [root / name for name in ("db", "manifest", "results", "logs")]
            for path in paths:
                path.write_text("content")
            artifacts = MaterializationArtifacts("orders", *paths)
            client = FakeS3Client()
            published = S3ArtifactPublisher(client, "bucket").publish(
                artifacts, RUN_ID, RUN_ID
            )
            keys = [upload[2] for upload in client.uploads]
            prefix = f"dbt/runs/{RUN_ID}/{RUN_ID}"
            self.assertEqual(
                keys,
                [
                    f"{prefix}/materialized.duckdb",
                    f"{prefix}/manifest.json",
                    f"{prefix}/run_results.json",
                    f"{prefix}/logs.txt",
                ],
            )
            self.assertEqual(published.relation_name, "orders")
            with self.assertRaisesRegex(RuntimeError, "upload failed"):
                S3ArtifactPublisher(FakeS3Client(fail_upload=True), "bucket").publish(
                    artifacts, RUN_ID, RUN_ID
                )


class FakeDuckDbConnection:
    def __init__(self):
        self.statements = []
        self.closed = False

    def execute(self, statement):
        self.statements.append(statement)
        return self

    def fetchall(self):
        return [("orders",), ('quoted"table',)]

    def close(self):
        self.closed = True


class LakeInputAdapterTests(unittest.TestCase):
    def test_missing_catalog_fails_before_connecting(self):
        connected = []
        with TemporaryDirectory() as directory:
            stager = DuckDbLakeInputStager(
                repository_root=Path(directory), connect=lambda path: connected.append(path)
            )
            with self.assertRaisesRegex(RunnerExecutionError, "catalog is not available"):
                stager.stage(RUN_ID, Path(directory) / "target", Path(directory))
        self.assertEqual(connected, [])

    def test_stages_tables_from_a_private_snapshot_and_closes_connection(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            catalog = root / str(RUN_ID) / "catalog.duckdb"
            catalog.parent.mkdir()
            catalog.write_text("catalog")
            worktree = root / "worktree"
            worktree.mkdir()
            connection = FakeDuckDbConnection()
            stager = DuckDbLakeInputStager(
                repository_root=root,
                environment={
                    "S3_ENDPOINT": "http://storage:9000",
                    "S3_BUCKET": "bucket",
                    "S3_ACCESS_KEY_ID": "access",
                    "S3_SECRET_ACCESS_KEY": "secret",
                },
                connect=lambda _: connection,
            )
            tables = stager.stage(RUN_ID, worktree / "target.duckdb", worktree)
            self.assertEqual(tables, ["orders", 'quoted"table'])
            self.assertTrue((worktree / "lake-catalog.duckdb").is_file())
            self.assertTrue(any("lake-catalog.duckdb" in sql for sql in connection.statements))
            self.assertTrue(any('CREATE TABLE "quoted""table"' in sql for sql in connection.statements))
            self.assertTrue(connection.closed)


class ProcessAndWorktreeAdapterTests(unittest.IsolatedAsyncioTestCase):
    async def test_process_adapter_uses_configured_limits(self):
        mocked = AsyncMock(return_value=(b"out", b"err", 0, False))
        with patch("runner_limits.configured_timeout_seconds", return_value=12), patch(
            "runner_limits.configured_memory_limit_bytes", return_value=512
        ), patch("runner_limits.run_limited_process", mocked):
            result = await LimitedDbtProcessRunner().run(["dbt", "build"])
        mocked.assert_awaited_once_with(["dbt", "build"], 12, 512)
        self.assertEqual(result.stdout, b"out")

    async def test_cancellation_terminates_the_limited_child_promptly(self):
        task = asyncio.create_task(
            run_limited_process(
                [sys.executable, "-c", "import time; time.sleep(30)"],
                30,
                256 * 1024 * 1024,
            )
        )
        await asyncio.sleep(0.05)
        task.cancel()
        with self.assertRaises(asyncio.CancelledError):
            await asyncio.wait_for(task, timeout=2)

    async def test_temporary_worktree_cleans_up_on_success_and_failure(self):
        factory = TemporaryWorktreeFactory()
        with factory.create() as worktree:
            success_path = worktree
            self.assertTrue(worktree.exists())
        self.assertFalse(success_path.exists())

        with self.assertRaisesRegex(RuntimeError, "failed"):
            with factory.create() as worktree:
                failure_path = worktree
                raise RuntimeError("failed")
        self.assertFalse(failure_path.exists())


if __name__ == "__main__":
    unittest.main()
