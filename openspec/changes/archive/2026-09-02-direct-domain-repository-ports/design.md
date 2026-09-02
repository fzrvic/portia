## Context

During the initial stages of domain model promotion, intermediary `*Record` data structures were retained in `apps/api/src/application/ports/` to maintain backward compatibility with existing application services, HTTP routers, and tests.

With the core domain models (`Dataset`, `LakeTable`, `RawAsset`, `RawFile`) fully defined, tested, and validated in `domain/`, repository traits can now directly consume and produce Domain Entities.

## Architecture & Boundary Flow

### Target 3-Tier Model

```
+-------------------------------------------------------------------------+
| 1. Delivery Tier (HTTP & MCP Routers)                                   |
|    - Maps Domain Entities to/from Delivery DTOs (e.g., DatasetResponse) |
+------------------------------------+------------------------------------+
                                     |
                                     v
+------------------------------------+------------------------------------+
| 2. Application Layer & Repository Traits                                |
|    - async fn find_dataset(&self, ...) -> Result<Option<Dataset>, String>|
|    - async fn list_lake_tables(&self, ...) -> Result<Vec<LakeTable>, ...>|
|    - Operates purely on rich domain entities and value objects          |
+------------------------------------+------------------------------------+
                                     |
                                     v
+------------------------------------+------------------------------------+
| 3. Infrastructure Tier (Postgres Repositories & SQLx)                   |
|    - Maps SQLx rows (DatasetRow, LakeTableRow) directly to/from Domain   |
|      Entities (Dataset, LakeTable, RawAsset)                            |
+-------------------------------------------------------------------------+
```

## Trait Signature Refactorings

### 1. DatasetRepository

```rust
#[async_trait::async_trait]
pub trait DatasetRepository: Send + Sync {
    async fn list_datasets(&self, workspace_id: Uuid) -> Result<Vec<Dataset>, String>;
    async fn find_dataset(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<Option<Dataset>, String>;
    async fn find_dataset_by_name(&self, workspace_id: Uuid, name: &DatasetName) -> Result<Option<Dataset>, String>;
    async fn create_dataset(&self, dataset: &Dataset) -> Result<(), String>;
    async fn update_dataset(&self, dataset: &Dataset) -> Result<(), String>;
    async fn delete_dataset(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<(), String>;
}
```

### 2. LakeRepository

```rust
#[async_trait::async_trait]
pub trait LakeRepository: Send + Sync {
    async fn list_lake_tables(&self, workspace_id: Uuid) -> Result<Vec<LakeTable>, String>;
    async fn find_lake_table(&self, workspace_id: Uuid, table_id: Uuid) -> Result<Option<LakeTable>, String>;
    async fn find_lake_table_by_name(&self, workspace_id: Uuid, name: &LakeTableName) -> Result<Option<LakeTable>, String>;
    async fn record_lake_table(&self, table: &LakeTable) -> Result<(), String>;
    async fn delete_lake_table(&self, workspace_id: Uuid, table_id: Uuid) -> Result<(), String>;
}
```

### 3. RawRepository

```rust
#[async_trait::async_trait]
pub trait RawRepository: Send + Sync {
    async fn list_assets(&self, workspace_id: Uuid) -> Result<Vec<RawAsset>, String>;
    async fn find_raw_asset(&self, workspace_id: Uuid, asset_id: Uuid) -> Result<Option<RawAsset>, String>;
    async fn find_raw_file(&self, workspace_id: Uuid, file_id: Uuid) -> Result<Option<RawFile>, String>;
    async fn create_asset(&self, asset: &RawAsset) -> Result<(), String>;
    async fn delete_asset(&self, workspace_id: Uuid, asset_id: Uuid) -> Result<(), String>;
}
```

## Migration Strategy

1. **Inward-Out Refactoring**:
   - Update `application/ports` trait definitions to accept/return domain types.
   - Update `infrastructure/postgres` implementations to construct domain aggregates directly from SQL rows.
   - Update `application/` services and `routes/` / `mcp/` handlers to operate directly on domain entities.
   - Remove redundant `*Record` structs that are no longer referenced.
2. **Preserve External API & MCP Contracts**:
   - Public JSON responses in `routes/` and MCP output schemas remain bit-for-bit identical.
