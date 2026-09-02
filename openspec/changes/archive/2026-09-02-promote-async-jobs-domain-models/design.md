## Context

See `proposal.md - Why`. Ingestion and reconciliation background jobs currently use `DatasetReconciliationJobRecord`, `LakeImportJobRecord`, `DatasetImportJobRecord`, `GoogleDriveImportJobRecord`, `KaggleFileRecord`, and `KaggleSearchResultRecord`.

The domain layer must own these background job entities and progress models independently of PostgreSQL persistence and Temporal workflow mechanics.

## Goals / Non-Goals

**Goals:**
- Implement `DatasetReconciliationJob`, `LakeImportJob`, `KaggleImportJob`, `GoogleDriveImportJob`, and `ImportProgress` in `domain/jobs/`.
- Implement `KaggleRemoteFile` and `KaggleSearchResult` in `domain/raw_assets/`.
- Update job repository ports in `application/ports/` to directly accept and return domain job entities.
- Update PostgreSQL job adapters to map rows directly to domain models.

**Non-Goals:**
- Modifying Temporal workflow identifiers or activity retry policies.

## Decisions

### Decision 1: Domain-Owned Job Models in `domain::jobs`

```rust
// domain/jobs/progress.rs
pub struct ImportProgress {
    pub bytes_downloaded: i64,
    pub max_bytes: i64,
}

impl ImportProgress {
    pub fn percentage(&self) -> Option<f64> {
        if self.max_bytes > 0 {
            Some((self.bytes_downloaded as f64 / self.max_bytes as f64) * 100.0)
        } else {
            None
        }
    }
}

// domain/jobs/reconciliation.rs
pub struct DatasetReconciliationJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub dataset_id: Uuid,
    pub operation: DatasetOperation,
    pub workflow_id: String,
    pub status: JobStatus,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

// domain/jobs/lake.rs
pub struct LakeImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_id: String,
    pub raw_file_ids: Vec<Uuid>,
    pub table_names: Vec<String>,
    pub created_table_ids: Vec<Uuid>,
    pub status: JobStatus,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

// domain/jobs/kaggle.rs
pub struct KaggleImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub raw_asset_id: Option<Uuid>,
    pub status: JobStatus,
    pub dataset_ref: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub progress: ImportProgress,
    pub terms_acknowledged_at: DateTime<Utc>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

// domain/jobs/google_drive.rs
pub struct GoogleDriveImportJob {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub raw_asset_id: Option<Uuid>,
    pub status: JobStatus,
    pub file_id: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub progress: ImportProgress,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}
```

### Decision 2: Direct Domain Job Repositories

Update `DatasetJobRepository`, `LakeJobRepository`, `RawJobRepository`, and `GoogleDriveJobRepository` to directly operate on these domain types while keeping transitional type aliases.

## Risks / Trade-offs

- **[Risk]** Updating references across Temporal workflow activities.  
  *Mitigation*: Provide transitional type aliases in port modules to maintain zero-churn activity compilation.
