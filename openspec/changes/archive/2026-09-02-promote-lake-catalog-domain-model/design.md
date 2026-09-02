## Context

See `proposal.md - Why`. Currently, lake table models and producer origins are fragmented across primitive helper functions in `domain/lake.rs`, DTO records in `application/ports/lake.rs`, and procedural SQL queries in `infrastructure/postgres/lake.rs`.

## Goals / Non-Goals

**Goals:**
- Implement `LakeProducer` enum capturing exact producer metadata for `RawFile`, `QueryExport`, and `DbtModel`.
- Implement `LakeTable` aggregate root combining identity, name, relation schema, producer origin, row count, and status.
- Encapsulate table deletion safeguards (e.g. verifying active dataset memberships) within domain invariants.
- Keep domain modules free of SQLx, Axum, Tokio, DuckDB, SQLite, and S3 dependencies.

**Non-Goals:**
- Changing database schema or SQL column layouts in PostgreSQL.
- Changing parquet file storage paths or DuckLake metadata formats.

## Decisions

### Decision 1: `LakeProducer` Lineage Representation

```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LakeProducer {
    RawFile {
        raw_file_id: Uuid,
    },
    QueryExport {
        execution_id: Uuid,
        source_table_name: Option<String>,
    },
    DbtModel {
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
        materialization_run_id: Uuid,
    },
}
```

*Rationale*: Unifies distinct producer relationships into a type-safe algebraic data type. Replaces string checks (`producer_type == "QUERY"`) with pattern matching.

### Decision 2: `LakeTable` Aggregate Root

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LakeTable {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: LakeTableName,
    pub schema: crate::domain::data_schema::RelationSchema,
    pub origin: LakeProducer,
    pub row_count: i64,
    pub status: LakeTableStatus,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
```

*Rationale*: Brings schema, name, lineage, and lifecycle status together under one aggregate root that protects domain invariants.

## Risks / Trade-offs

- **[Risk]** Mapping complex SQL join queries (`lake_tables` JOIN `lake_table_origins`) to `LakeTable`.  
  *Mitigation*: Implement clean `From`/`TryFrom` conversion helpers in `PostgresLakeRepository` and verify with existing database integration tests.
