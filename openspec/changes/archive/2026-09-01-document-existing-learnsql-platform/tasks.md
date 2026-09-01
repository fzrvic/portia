## 1. Capability Evidence Audit

- [x] 1.1 Cross-check `workspace-management` and `data-environments` against workspace/environment domain validation, routes, application services, PostgreSQL repositories, migrations, and UI selectors; verify every normative requirement has an active implementation or test reference.
- [x] 1.2 Cross-check `raw-data-ingestion` and `lake-catalog` against upload and external-import adapters, Lake application services, storage/catalog adapters, job routes, and repository UI; verify supported formats, provenance, naming, and compensation match executable tests.
- [x] 1.3 Cross-check `dataset-reconciliation` against dataset domain rules, refresh scope and membership types, outbox/revision repositories, DuckDB/SQLite reconciliation, and failure tests; verify both provider layouts and rollback semantics are evidenced.
- [x] 1.4 Cross-check `query-execution` against execution domain policy, application services and ports, both SQL drivers, Temporal workflow/activity code, HTTP/SSE handlers, MCP query behavior, and workbench history/results; verify read-only, cancellation, and 1,000-row behavior with existing tests.
- [x] 1.5 Cross-check `dbt-transformation` against dbt domain validation, revision/run repositories, Rust workflow activities, the Python runner, migrations, API contracts, and disaster-recovery verifiers; verify concurrency, testing, promotion, rollback, cancellation, and retention requirements are evidenced.
- [x] 1.6 Cross-check `durable-workflows`, `protocol-interfaces`, and `interactive-sql-workbench` against workflow registrations/options, route and MCP inventories, OpenAPI, README operational contracts, and React components; verify queue names, authentication, task behavior, destructive confirmations, and UI composition are current.

## 2. Architecture and Contract Verification

- [x] 2.1 Run `cargo test --manifest-path apps/api/Cargo.toml --lib architecture_tests` and verify the documented domain, application, workflow, route, and infrastructure dependency directions pass.
- [x] 2.2 Run `python3 apps/api/tests/verify_architecture_boundaries.py` and verify the independent source-boundary audit passes.
- [x] 2.3 Run `python3 apps/api/tests/verify_dbt_api_contract.py` and `python3 apps/api/tests/verify_dbt_migrations.py` and verify the documented dbt HTTP schemas and persistence constraints pass.
- [x] 2.4 Run the repository's MCP contract tests and verify declared tools, resources, resource templates, authentication, task fallback, and destructive confirmations agree with `protocol-interfaces`.

## 3. OpenSpec Baseline Finalization

- [x] 3.1 Run `openspec validate document-existing-learnsql-platform --type change --strict --no-interactive` and verify the proposal, design, ten delta specs, and task checklist pass strict validation.
- [x] 3.2 Review the evidence-audited delta with maintainers and verify any discrepancy is either corrected in this documentation change or opened as a separate behavior-change proposal.
- [x] 3.3 Archive `document-existing-learnsql-platform` after approval and verify the ten capabilities appear under `openspec/specs/` as the main baseline with no runtime files changed.
