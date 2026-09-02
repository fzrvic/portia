## Context

See `proposal.md - Why`. Currently, `apps/api/src/application/ports/environment.rs` uses `DataEnvironmentRecord` and converts it manually to `ProviderType`.

The domain layer must own `DataEnvironment` as an aggregate root encapsulating engine types, storage configurations, database paths, and config transformations without SQLx, Axum, or Tokio dependencies.

## Goals / Non-Goals

**Goals:**
- Implement `DataEnvironment` aggregate root in `domain/environments/`.
- Update `EnvironmentRepository` port to directly accept and return `DataEnvironment`.
- Update PostgreSQL environment repository adapter to map rows directly to `DataEnvironment`.

**Non-Goals:**
- Changing environment database schemas or SQL queries.

## Decisions

### Decision 1: Domain-Owned `DataEnvironment` Aggregate Root

```rust
pub struct DataEnvironment {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub provider_type: ProviderType,
    pub engine_type: String,
    pub storage_type: String,
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl DataEnvironment {
    pub fn new(
        id: Uuid,
        workspace_id: Uuid,
        name: &str,
        provider_type: ProviderType,
        config: Option<serde_json::Value>,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        let valid_name = validate_environment_name(name)?;
        Ok(Self {
            id,
            workspace_id,
            name: valid_name,
            provider_type,
            engine_type: provider_type.default_engine_type().to_string(),
            storage_type: provider_type.default_storage_type().to_string(),
            config: config.unwrap_or_else(|| serde_json::json!({})),
            created_at,
        })
    }

    pub fn database_filename(&self) -> String {
        format!("{}{}", self.id, self.provider_type.default_file_extension())
    }

    pub fn update_config(&mut self, new_config: serde_json::Value) {
        self.config = new_config;
    }
}
```

### Decision 2: Direct Domain EnvironmentRepository Port

```rust
#[async_trait::async_trait]
pub trait EnvironmentRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<DataEnvironment>, String>;
    async fn find(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<Option<DataEnvironment>, String>;
    async fn create(
        &self,
        workspace_id: Uuid,
        input: CreateEnvironmentInput,
    ) -> Result<DataEnvironment, String>;
    async fn update_config(
        &self,
        environment_id: Uuid,
        config: serde_json::Value,
    ) -> Result<DataEnvironment, String>;
    async fn delete(&self, environment_id: Uuid) -> Result<(), String>;
    async fn list_all(&self) -> Result<Vec<DataEnvironment>, String>;
    async fn workspace_ids(&self) -> Result<Vec<Uuid>, String>;
    async fn legacy_workspace_ids(&self) -> Result<Vec<Uuid>, String>;
    async fn delete_legacy(&self, workspace_id: Uuid) -> Result<u64, String>;
}
```

## Risks / Trade-offs

- **[Risk]** Updating references across services and reconciliation engines.  
  *Mitigation*: Provide type alias `pub type DataEnvironmentRecord = DataEnvironment;` in `application::ports::environment`.
