## Context

See `proposal.md - Why`. Currently, raw asset domain concepts are split between name/format checks in `domain/raw_assets.rs`, separate DTOs in `application/ports/raw.rs`, `application/ports/raw_job.rs`, and `application/ports/google_drive_job.rs`, and procedural extraction logic in `infrastructure/storage/`.

## Goals / Non-Goals

**Goals:**
- Implement `ImportProvider` enum modeling `DirectUpload`, `Kaggle`, and `GoogleDrive` sources.
- Implement `RawAsset` aggregate root owning one or more `RawFile` entities.
- Validate format constraints and uncompressed size safety in domain rules.
- Keep the domain free from object storage SDK, filesystem, and multipart framework dependencies.

**Non-Goals:**
- Modifying S3-compatible storage bucket structures or raw file naming schemes on disk.
- Changing multipart upload wire formats.

## Decisions

### Decision 1: `ImportProvider` Provenance Representation

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImportProvider {
    DirectUpload,
    Kaggle {
        dataset_ref: String,
        source_metadata: serde_json::Value,
    },
    GoogleDrive {
        file_id: String,
        source_metadata: serde_json::Value,
    },
}
```

*Rationale*: Unifies different import methods into a clean enum, centralizing provider metadata validation.

### Decision 2: Aggregate Relationship Between `RawAsset` and `RawFile`

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawAsset {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: RawAssetName,
    pub format: RawAssetFormat,
    pub provider: ImportProvider,
    pub total_size_bytes: u64,
    pub files: Vec<RawFile>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawFile {
    pub id: Uuid,
    pub asset_id: Uuid,
    pub relative_path: String,
    pub format: RawAssetFormat,
    pub file_size_bytes: u64,
    pub row_count: Option<i64>,
}
```

*Rationale*: Models single-file assets and multi-file archives consistently. Invariants such as "a non-archive asset contains exactly 1 raw file" are enforced directly by the aggregate.

## Risks / Trade-offs

- **[Risk]** Updating repositories that query `raw_files` independently of `raw_assets`.  
  *Mitigation*: Keep fine-grained query methods in `RawRepository` while returning rich domain types.
