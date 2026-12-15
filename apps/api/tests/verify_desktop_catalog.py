"""Offline native DuckLake publication, upgrade and recovery acceptance checks."""
import argparse
import json
from pathlib import Path
import shutil
import sqlite3
from contextlib import closing
import tempfile
import time
import unittest
import uuid

from desktop_support import EngineSession

ENGINE = RUNTIME = EXTENSIONS = None


class CatalogAcceptance(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="portia-catalog-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.bundle = self.root / "extensions"
        shutil.copytree(EXTENSIONS, self.bundle)
        self.fixture = self.root / "input.sqlite"
        with closing(sqlite3.connect(self.fixture)) as c, c:
            c.executescript('CREATE TABLE "sales data"(id INTEGER, label TEXT); INSERT INTO "sales data" VALUES(1,\'café\'),(2,NULL);')

    def session(self, bundled=True):
        return EngineSession(ENGINE, self.root / "state", RUNTIME, self.bundle if bundled else None)

    def workspace(self, session):
        return session.call("create_workspace", name="Catalog")['id']

    def catalog(self, session, ws):
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            status = session.call("get_catalog", workspace_id=ws)
            if not status["pending"]:
                return status["publication"]
            time.sleep(.03)
        self.fail(status)

    def import_table(self, session, ws):
        task = session.call("import_sqlite", workspace_id=ws, source=str(self.fixture), table="sales data")
        done = session.wait_task(ws, task['id'], timeout=30)
        self.assertEqual(done['status'], 'COMPLETED', done)
        return done

    def change(self, session, ws, **change):
        task = session.call('change_dataset', workspace_id=ws, change=change)
        done = session.wait_task(ws, task['id'], timeout=30)
        self.assertEqual(done['status'], 'COMPLETED', done)
        self.assertFalse(done['result'].get('publication_pending'), done)
        return done

    def setup_environment(self, session):
        ws = self.workspace(session)
        self.import_table(session, ws)
        table = self.catalog(session, ws)['tables'][0]['id']
        dataset, env = str(uuid.uuid4()), str(uuid.uuid4())
        self.change(session, ws, type='create_dataset', id=dataset, name='analytics', table_ids=[table])
        task = self.change(session, ws, type='create_environment', id=env, name='Analyst', dataset_ids=[dataset])
        return ws, dataset, env, task

    def query(self, session, ws, env, sql):
        task = session.call('submit_query', workspace_id=ws, environment_id=env, sql=sql)
        return session.wait_task(ws, task['id'])

    def test_dataset_environment_update_and_workspace_isolation(self):
        with self.session() as session:
            ws, dataset, env, _ = self.setup_environment(session)
            query = self.query(session, ws, env, 'SELECT count(*) n FROM analytics."sales data"')
            self.assertEqual(query['result']['rows'], [{'n': 2}], query)
            other = self.workspace(session)
            self.catalog(session, other)
            denied = self.query(session, other, env, 'SELECT 1')
            self.assertEqual(denied['status'], 'FAILED', denied)
            with self.assertRaisesRegex(RuntimeError, 'another workspace'):
                session.call('change_dataset', workspace_id=other, change={'type':'create_environment', 'id':str(uuid.uuid4()), 'name':'Denied', 'dataset_ids':[dataset]})
            self.change(session, ws, type='update_dataset', id=dataset, expected_revision=1, table_ids=[])
            removed = self.query(session, ws, env, 'SELECT * FROM analytics."sales data"')
            self.assertEqual(removed['status'], 'FAILED', removed)
            stale = session.call('change_dataset', workspace_id=ws, change={'type':'update_dataset', 'id':dataset, 'expected_revision':1, 'table_ids':[]})
            self.assertEqual(session.wait_task(ws, stale['id'])['status'], 'FAILED')
            with self.assertRaisesRegex(RuntimeError, 'Remove the dataset'):
                session.call('change_dataset', workspace_id=ws, change={'type':'delete_dataset','id':dataset,'expected_revision':2})
            self.change(session, ws, type='update_environment', id=env, expected_revision=1, dataset_ids=[])
            self.change(session, ws, type='delete_dataset', id=dataset, expected_revision=2)
            self.assertEqual(session.call('list_datasets', workspace_id=ws), [])

    def test_environment_metadata_receipt_recovery_after_commit(self):
        with self.session() as session:
            ws, dataset, env, done = self.setup_environment(session)
            publication = self.catalog(session, ws)
        with closing(sqlite3.connect(self.root / 'state/metadata.sqlite')) as c, c:
            c.execute("UPDATE local_tasks SET status='PROCESSING',result=NULL,cancel_requested=1 WHERE id=?", (done['id'],))
            c.execute("UPDATE local_query_environments SET state='PENDING',applied_source_revision=NULL,applied_snapshot_id=NULL")
        with self.session() as session:
            restored = session.call('get_task', workspace_id=ws, task_id=done['id'])
            self.assertEqual(restored['status'], 'COMPLETED')
            environments = session.call('list_environments', workspace_id=ws)
            self.assertEqual(len(environments), 1)
            self.assertEqual(environments[0]['state'], 'READY')
            self.assertEqual(publication, self.catalog(session, ws))
            self.assertEqual(self.query(session, ws, env, 'SELECT count(*) n FROM analytics."sales data"')['result']['rows'], [{'n':2}])

    def test_dbt_promotion_propagates_into_environment(self):
        if not RUNTIME.is_file():
            self.skipTest('requires bundled dbt runtime')
        with self.session() as session:
            ws = self.workspace(session)
            self.catalog(session, ws)
            project = session.call('create_dbt_project', workspace_id=ws, name='Models')
            revision = session.call('save_dbt_model', workspace_id=ws, project_id=project['id'], expected_revision_id=None, name='totals', sql='SELECT 1 amount', tests=[])
            def build(revision):
                task = session.call('build_dbt', workspace_id=ws, project_id=project['id'], revision_id=revision['id'], model_id=revision['models'][0]['id'])
                done = session.wait_task(ws, task['id'], timeout=90)
                self.assertEqual(done['status'], 'COMPLETED', done)
                self.assertFalse(done['result'].get('publication_pending'), done)
            build(revision)
            publication = self.catalog(session, ws)
            table = publication['tables'][0]['id']
            dataset, env = str(uuid.uuid4()), str(uuid.uuid4())
            self.change(session, ws, type='create_dataset', id=dataset, name='analytics', table_ids=[table])
            self.change(session, ws, type='create_environment', id=env, name='Analyst', dataset_ids=[dataset])
            self.assertEqual(self.query(session, ws, env, 'SELECT amount FROM analytics.totals')['result']['rows'], [{'amount':1}])
            revision = session.call('save_dbt_model', workspace_id=ws, project_id=project['id'], expected_revision_id=revision['id'], name='totals', sql='SELECT 2 amount', tests=[])
            build(revision)
            next_publication = self.catalog(session, ws)
            self.assertEqual(next_publication['tables'][0]['id'], table)
            self.assertGreater(next_publication['snapshot_id'], publication['snapshot_id'])
            self.assertEqual(self.query(session, ws, env, 'SELECT amount FROM analytics.totals')['result']['rows'], [{'amount':2}])

    def test_offline_publication_stable_identity_and_restart(self):
        with self.session() as session:
            ws = self.workspace(session)
            self.assertEqual(self.catalog(session, ws)['tables'], [])
            self.import_table(session, ws)
            publication = self.catalog(session, ws)
            self.assertEqual(publication['source_revision'], 1)
            self.assertEqual(publication['tables'][0]['schema']['name'], 'sales data')
            self.assertEqual(publication['tables'][0]['schema']['row_count'], 2)
            other = self.workspace(session)
            self.assertEqual(self.catalog(session, other)['tables'], [])
        self.assertTrue(list((self.root / 'state/workspaces' / ws / 'lake/data').rglob('*.parquet')))
        with self.session() as session:
            self.assertEqual(publication, self.catalog(session, ws))

    def test_projection_loss_repairs_from_receipt_without_new_snapshot(self):
        with self.session() as session:
            ws = self.workspace(session)
            self.import_table(session, ws)
            publication = self.catalog(session, ws)
        with closing(sqlite3.connect(self.root / 'state/metadata.sqlite')) as c, c:
            c.execute('DELETE FROM local_catalogs')
        with self.session() as session:
            self.assertEqual(publication, self.catalog(session, ws))

    def test_existing_unpublished_workspace_is_upgraded(self):
        with self.session(bundled=False) as session:
            ws = self.workspace(session)
            self.import_table(session, ws)
        with self.session() as session:
            publication = self.catalog(session, ws)
            self.assertEqual(publication['source_revision'], 1)
            self.assertEqual(len(publication['tables']), 1)

    def test_extension_failure_preserves_committed_import_then_repairs(self):
        with self.session() as session:
            ws = self.workspace(session)
            self.catalog(session, ws)
            extension = self.bundle / 'ducklake.duckdb_extension'
            original = extension.read_bytes()
            replacement = self.bundle / 'replacement'
            replacement.write_bytes(b'tampered')
            replacement.replace(extension)
            done = self.import_table(session, ws)
            self.assertTrue(done['result']['publication_pending'])
            status = session.call('get_catalog', workspace_id=ws)
            self.assertTrue(status['pending'])
            self.assertIn('checksum', status['error'])
        replacement.write_bytes(original)
        replacement.replace(extension)
        with self.session() as session:
            self.assertEqual(self.catalog(session, ws)['source_revision'], 1)

    def test_import_receipt_repairs_completion_after_crash_and_cancel(self):
        with self.session() as session:
            ws = self.workspace(session)
            done = self.import_table(session, ws)
        # Reproduce death after the data COMMIT, before SQLite task completion.
        with closing(sqlite3.connect(self.root / 'state/metadata.sqlite')) as c, c:
            c.execute("UPDATE local_tasks SET status='PROCESSING',result=NULL,cancel_requested=1 WHERE id=?", (done['id'],))
        with self.session() as session:
            restored = session.call('get_task', workspace_id=ws, task_id=done['id'])
            self.assertEqual(restored['status'], 'COMPLETED')
            self.assertEqual(restored['result']['imported_rows'], 2)
            self.assertEqual(self.catalog(session, ws)['source_revision'], 1)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--engine', type=Path, required=True)
    parser.add_argument('--runtime', type=Path, default=Path('unused'))
    parser.add_argument('--extensions', type=Path, required=True)
    args, remaining = parser.parse_known_args()
    ENGINE, RUNTIME, EXTENSIONS = args.engine.resolve(), args.runtime.resolve(), args.extensions.resolve()
    unittest.main(argv=[__file__, *remaining])
