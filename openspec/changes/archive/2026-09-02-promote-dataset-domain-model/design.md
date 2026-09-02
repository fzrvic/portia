## Context

See `proposal.md - Why`. Currently, dataset business logic is split between simple validation in `domain/datasets.rs`, persistence DTOs in `application/ports/dataset.rs`, and procedural membership manipulation in `application/dataset.rs`.

## Goals / Non-Goals

**Goals:**
- Implement `DatasetName` value object and `Dataset` entity in `domain/datasets/`.
- Protect dataset invariants:
  - Dataset names must be trimmed, non-empty, and at most 255 characters.
  - Table membership is represented as a set of unique Lake table UUIDs.
  - Operations (`Create`, `Update`, `Delete`) are strongly typed enums with parsing and display traits.
- Enable pure unit testing of dataset business rules without database dependencies.

**Non-Goals:**
- Changing database column layouts or SQL schema.
- Changing JSON response structures in HTTP or MCP delivery layers.

## Decisions

### Decision 1: `Dataset` Aggregate Root with Set-Based Memberships

```rust
pub struct Dataset {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: DatasetName,
    pub description: Option<String>,
    pub lake_table_ids: std::collections::BTreeSet<Uuid>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
```

*Rationale*: Using `BTreeSet<Uuid>` enforces deduplication of lake table IDs automatically while providing deterministic ordering.

### Decision 2: `DatasetOperation` Enum

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DatasetOperation {
    Create { name: DatasetName, table_ids: Vec<Uuid> },
    Update { new_name: Option<DatasetName>, table_ids: Vec<Uuid> },
    Delete,
}
```

*Rationale*: Replaces error-prone string constants (`"CREATE"`, `"UPDATE"`, `"DELETE"`) with an exhaustive enum that guarantees matching payload structures for each operation type.

## Risks / Trade-offs

- **[Risk]** Breaking repository implementations when switching from `DatasetRecord` to `Dataset`.  
  *Mitigation*: Update `PostgresDatasetRepository` mapping to construct `Dataset` entities and verify with existing integration and contract tests (`cargo test --all-targets`).
