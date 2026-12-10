# dbt Lake-table recovery drill

Run this drill in a non-production workspace before relying on a new release,
S3 bucket, or DuckLake migration. Do not run the restore steps
against a production workspace without an incident owner and a verified backup.

## Recovery boundaries

| Component | Canonical data | Recovery source | Expected result |
| --- | --- | --- | --- |
| dbt project definitions | S3 `dbt/projects/<workspace>/<project>/revisions/` | Bucket/object-version backup | Current immutable revision hydrates into the runner worktree. |
| dbt execution artifacts | S3 `dbt/runs/<workspace>/<run>/` | Bucket/object-version backup | Run metadata remains auditable; artifacts can be restored for its retention window. |
| Lake table data | DuckLake catalog and S3 `lake/<workspace>/data/` | Consistent catalog plus data-prefix backup | Existing Lake tables remain queryable. |
| Refresh state and jobs | PostgreSQL | Point-in-time PostgreSQL backup | A pending outbox event is retried without duplicate environment swaps. |

## Quarterly drill

1. Create a disposable workspace with one raw Lake table and one dbt model that
   uses `source('portia_lake', '<table>')`.
2. Materialize it and record the run ID, project revision ID, Lake-table origin,
   and the DuckDB/SQLite environment contents.
3. Verify S3 contains the immutable revision below
   `dbt/projects/<workspace>/<project>/revisions/<revision>/`. Verify the
   runner image contains only the approved, pinned dbt package bundle.
4. Simulate loss of a runner worktree. A subsequent materialization must
   hydrate the saved revision from S3 and finish successfully without network
   package installation.
5. Simulate a failed promotion by cancelling a materialization after it starts.
   Confirm the previous canonical Lake table remains queryable and no failed
   output is registered as a new origin.
6. Restore a copy of the disposable workspace's PostgreSQL and S3 data into an
   isolated environment. Start the worker and confirm pending Lake outbox events
   coalesce into one workspace refresh and the environment revision advances.
7. Allow a test run/revision to age beyond seven days, trigger the retention
   worker, and verify only `dbt/runs/<workspace>/<run>/` and the superseded
   revision payload (including abandoned drafts) are removed. Current revisions
   and `lake/<workspace>/data/` must remain present.

## Incident recovery order

1. Stop new dbt materialization requests and preserve PostgreSQL and S3 logs.
2. Restore PostgreSQL first, then the matching DuckLake catalog and S3 Lake
   data. These are a consistency pair.
3. Restore immutable dbt revision content under its S3 prefix, then restart
   API, worker, and runner services with their normal object-storage settings.
4. Let the worker replay queued refreshes. Do not manually copy a dbt runner's
   temporary DuckDB file into DuckLake; promotion must use the normal rollback
   path.
5. Re-run the validation materialization from the quarterly drill and compare
   its Lake origin and environment state with the pre-incident record.

Record recovery duration, failed step, restored revision/run IDs, and any data
consistency discrepancy after every drill or incident.

## Drill record — 2026-08-21

**Environment:** isolated logical PostgreSQL restore database on the local
Compose stack; new drill records used the disposable `dbt_e2e_*` and
`dbt_failure_*` test projects. The recovery database and temporary S3 backup
copy were removed after the checks.

| Check | Result | Evidence |
| --- | --- | --- |
| PostgreSQL backup and restore | Passed | A `pg_dump` restore contained 1 workspace, 86 dbt revisions, and 42 outbox rows. |
| S3 immutable-revision restore | Passed | One object for revision `23a7df86-35b3-41fb-9c15-5d9e2661c7e9` was copied to a drill backup prefix, deleted from its canonical prefix, restored, and found again. |
| Worktree hydration after restore | Passed | Materialization `a48fe0ef-42ed-460a-840a-5c4e7a6928cb` completed from the restored revision. |
| Failed-promotion rollback | Passed | `verify_dbt_lake_failure_paths.py` passed the dbt-test, timeout, cancellation, and registration-failure cases while preserving the prior Lake table in both environments. |
| Outbox replay | Passed | Pending event `f91deb4a-89d4-498a-ae8b-51e5b2a9842d` was dispatched by the worker at Lake revision 44; both environment refresh states reached that revision. |

No data-consistency discrepancy was observed. The PostgreSQL dump/restore took
under 10 seconds, the S3 copy/delete/restore under 4 seconds, and the
post-restore materialization completed in about 11 seconds. The seven-day
retention lifecycle remains covered by its automated test and is exercised
separately with an aged disposable record before a production cutover.

## Retention lifecycle drill — 2026-08-21

**Environment:** local Compose, used as the only available production-like
deployment. The drill used disposable `retention_drill_*` projects and restored
the worker's normal 86,400-second scheduler cadence afterward.

- An eight-day completed run and superseded model revision were removed from
  S3; `artifacts_purged_at` and `storage_purged_at` were set only after their
  object deletion succeeded.
- A six-day-23-hour artifact retained its S3 prefix and had no purge marker.
- The current project revision and canonical Lake table remained available;
  DuckDB and SQLite both returned the expected current value after cleanup.

This proves the configured seven-day selection boundary and normal worker
cleanup path in Compose. Repeat this scoped drill in an actual deployment once
one exists before production cutover.

## Lost-runner recovery drill — 2026-08-21

**Environment:** local Compose. The automated failure-path suite materialized a
disposable model, started a deliberately long replacement run, then killed the
Python `dbt-runner` after its named Temporal activity had started. A replacement
runner was started immediately.

- The external activity heartbeat timeout is 60 seconds; the execution
  start-to-close budget remains 25 minutes and its retry policy permits one
  attempt only.
- Lost run `0933aab0-da73-4712-a6b0-bce9af5833bd` reached `FAILED` with
  `Activity task timed out`.
- PostgreSQL verification found zero `lake_table_origins` rows and zero
  `lake_change_outbox` rows for that run. The previous canonical Lake table
  remained published, as asserted by the Compose failure-path test.

This verifies that a runner loss fails the durable run without a generic dbt
retry or duplicate Lake promotion. Repeat the exercise before enabling a
second production runner replica.
