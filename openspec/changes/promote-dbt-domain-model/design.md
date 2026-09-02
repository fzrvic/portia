## Context

See `proposal.md - Why`. Currently, dbt domain concepts are split between validation helpers in `domain/dbt/`, flat DTOs in `application/ports/dbt/`, and procedural run coordination in `application/dbt_materialization.rs`.

The domain layer must have zero dependencies on SQLx, Axum, Tokio, Temporal, filesystem, or serialization adapters. Repository traits in `application/ports/dbt.rs` must directly accept and return rich domain entities (`DbtProject`, `DbtModel`, `DbtMaterializationRun`) without intermediary `*Record` DTOs.

## Goals / Non-Goals

**Goals:**
- Implement `DbtProject` aggregate root that owns `DbtModel` entities and produces immutable `DbtProjectRevision` snapshots.
- Implement `DbtMaterializationRun` entity with guarded status transitions (`start`, `complete`, `fail`, `cancel`).
- Direct Domain Repository Ports: `DbtProjectRepository` and `DbtMaterializationRepository` directly accept and return domain entities (`DbtProject`, `DbtModel`, `DbtMaterializationRun`).
- Eliminate anemic `DbtProjectRecord`, `DbtModelRecord`, `DbtProjectRevisionRecord`, and `DbtMaterializationRunRecord` DTOs.
- Protect manifest consistency and test definitions at construction time in domain code.
- Keep the domain layer independent of filesystem, dbt runner CLI, and database persistence mechanics.

**Non-Goals:**
- Modifying dbt runner container execution or Jinja compilation templates.
- Changing database table schema or column layouts.

## Architecture & Decisions

### Decision 1: `DbtProject` Aggregate & `DbtProjectRevision`

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbtProject {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: DbtProjectName,
    pub models: Vec<DbtModel>,
    pub active_revision_id: Option<Uuid>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbtProjectRevision {
    pub id: Uuid,
    pub project_id: Uuid,
    pub revision_number: i64,
    pub manifest_snapshot: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
```

*Rationale*: Encapsulates the relationship between mutable working project drafts and immutable materialization revision snapshots.

### Decision 2: Direct Domain Repository Ports

```rust
#[async_trait::async_trait]
pub trait DbtProjectRepository: Send + Sync {
    async fn find_project(&self, workspace_id: Uuid, project_id: Uuid) -> Result<Option<DbtProject>, String>;
    async fn save_project(&self, project: &DbtProject) -> Result<(), String>;
    async fn find_model(&self, workspace_id: Uuid, model_id: Uuid) -> Result<Option<DbtModel>, String>;
    async fn list_models(&self, workspace_id: Uuid, project_id: Uuid) -> Result<Vec<DbtModel>, String>;
}
```

*Rationale*: Eliminates anemic intermediary records. `PostgresDbtProjectRepository` maps SQLx rows directly to `DbtProject` and `DbtModel`.

### Decision 3: Guarded State Transitions for Materialization Runs

```rust
impl DbtMaterializationRun {
    pub fn start(&mut self) -> Result<(), String> {
        if self.status != DbtMaterializationStatus::Queued {
            return Err("Invalid state transition".to_string());
        }
        self.status = DbtMaterializationStatus::Running;
        self.started_at = Some(chrono::Utc::now());
        Ok(())
    }
}
```

*Rationale*: Prevents invalid state overrides during asynchronous callbacks and retries.

## Risks / Trade-offs

- **[Risk]** Updating existing dbt repository traits.  
  *Mitigation*: Implement direct SQL-to-domain mappings in `PostgresDbtProjectRepository` and verify with existing contract tests.
