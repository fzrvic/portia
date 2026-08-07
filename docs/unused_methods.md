# Unused Methods and Dead Code Documentation

This document lists the functions, methods, and structures identified as unused (dead code) across both the `learnsql-api` and `learnsql-worker` binaries in the backend codebase (`apps/api`).

---

## Unused Functions & Methods

| File | Function / Method | Line Range | Description |
| :--- | :--- | :--- | :--- |
| [`data_loader.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/data_loader.rs) | [`provision`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/data_loader.rs#L33-L56) | L33-L56 | Seeding logic for loading pre-defined SQL data into databases. |
| [`data_loader.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/data_loader.rs) | [`provision_from_path`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/data_loader.rs#L58-L82) | L58-L82 | Runs database seeding using SQL scripts from custom local paths. |
| [`dataset_repository.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/dataset_repository.rs) | [`source_path`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/dataset_repository.rs#L17-L29) | L17-L29 | Utility helper to find template sqlite/duckdb path. |
| [`kaggle.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/kaggle.rs) | [`KaggleClient::from_env_or_err`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/kaggle.rs#L240-L243) | L240-L243 | Instantiates Kaggle HTTP client from environment or errors out. |
| [`kaggle.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/kaggle.rs) | [`is_sqlite_name`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/kaggle.rs#L465-L470) | L465-L470 | Helper checking file name extensions for SQLite files. |
| [`dataset.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/repository/dataset.rs) | [`create_repository_dataset`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/repository/dataset.rs#L52-L90) | L52-L90 | Repository dataset database record creation function. |
| [`dataset.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/repository/dataset.rs) | [`update_repository_dataset`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/repository/dataset.rs#L92-L133) | L92-L133 | Modifies properties/tables of a repository dataset record. |
| [`dataset.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/repository/dataset.rs) | [`delete_repository_dataset`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/repository/dataset.rs#L135-L162) | L135-L162 | Removes dataset record and cleans associated tables. |
| [`raw.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/job/raw.rs) | [`update_kaggle_import_progress`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/job/raw.rs#L70-L83) | L70-L83 | Updates download byte counts for raw Kaggle import jobs. |
| [`storage.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs) | [`provision_environment_database`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs#L3-L17) | L3-L17 | Resolves provider and initiates environment DB provisioning. |
| [`storage.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs) | [`provision_sqlite`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs#L19-L26) | L19-L26 | Copies SQLite base template file to target storage directory. |
| [`storage.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs) | [`provision_duckdb`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs#L28-L38) | L28-L38 | Copies DuckDB base template file to target storage directory. |
| [`storage.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs) | [`provision_duckdb_file`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs#L40-L47) | L40-L47 | Underlying file operations copy utility for DuckDB templates. |
| [`storage.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs) | [`quote_identifier`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs#L114-L116) | L114-L116 | Places double quotes around SQL identifiers for safety. |
| [`storage.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs) | [`sqlite_value_to_sql`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/storage.rs#L118-L137) | L118-L137 | Converts rusqlite `ValueRef` enumerants to SQL text representation. |

---

## Unused Structures and Constants

The following types and constants are defined but never constructed or read:

* **Constants**:
  * `MAX_UPLOAD_BYTES` in [`src/services/dataset_repository.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/dataset_repository.rs#L7) & [`src/services/repository/raw.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/repository/raw.rs#L7)
  * `SEARCH_LIMIT` in [`src/services/kaggle.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/kaggle.rs#L20)
* **API Models** (in [`src/models.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/models.rs)):
  * `User` (L7)
  * `Workspace` (L15)
  * `QueryEngine` (L25)
  * `Storage` (L35)
  * `Dataset` (L46)
  * `RepositoryDataset` (L95)
  * `CreateLakeTableFromQueryReq` (L104)
  * `CreateLakeTableFromQueryRes` (L111)
  * `CreateLakeImportReq` (L117)
  * `CreateRepositoryDatasetReq` (L123)
  * `UpdateRepositoryDatasetReq` (L130)
  * `QueryExecution` (L168)
  * `CreateWorkspaceReq` (L187)
  * `CreateDatasetReq` (L193)
  * `ImportDatasetReq` (L203)
  * `UpdateDatasetReq` (L210)
  * `CreateKaggleImportReq` (L216)
  * `KaggleFile` (L226)
  * `KaggleSearchResult` (L233)
  * `CreateEnvironmentReq` (L277)
  * `ExecuteQueryReq` (L284)
  * `ColumnSchema` (L291)
  * `TableSchema` (L300)
* **Workspace Services**:
  * `WorkspaceDetails` (in [`src/services/workspace.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/workspace.rs#L8))
  * `WorkspaceFiles` (in [`src/services/workspace.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/workspace.rs#L15))
* **Job & Client structs**:
  * `JobManager` (in [`src/services/execution.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/execution.rs#L8))
  * `SubmitError` (in [`src/services/execution.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/execution.rs#L13))
  * `TemporalClient` (in [`src/services/temporal_client.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/temporal_client.rs#L18))
  * `KaggleAsset` (in [`src/services/kaggle.rs`](file:///home/vicky/Documents/develop/learnsql/apps/api/src/services/kaggle.rs#L38))
