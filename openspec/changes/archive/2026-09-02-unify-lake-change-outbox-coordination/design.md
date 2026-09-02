## Context

See proposal.md - Why.

## Goals / Non-Goals

**Goals:**
- Provide `LakeChangeType` enum in `domain/lake/` (`Created`, `Replaced`, `Deleted`, `Materialized`, `DatasetMembershipChanged`).
- Provide `LakeChangeEvent` struct in `domain/lake/` (or `application/ports/lake_change_outbox.rs`).
- Provide `PostgresLakeChangeOutboxRepository::record_event_conn(&mut PgConnection, &LakeChangeEvent) -> Result<(), String>`.
- Refactor all 7+ places executing duplicate `INSERT INTO lake_change_outbox` raw SQL to use the typed helper.

**Non-Goals:**
- Changing dispatcher polling or batch acknowledgment behavior.
- Altering the `lake_change_outbox` database table columns or semantics.

## Decisions

### Decision 1: Strongly Typed Change Types in Domain
- Instead of raw string literals like `"DATASET_MEMBERSHIP_CHANGED"`, define `LakeChangeType` with `as_str()` and `FromStr` in the domain layer.

### Decision 2: Transactional Connection Helper Pattern
- Because outbox insertions must participate in the caller repository's PostgreSQL transaction (`&mut *tx`), provide a helper function `PostgresLakeChangeOutboxRepository::record_event_conn` accepting `&mut PgConnection` to cleanly insert the event within the open transaction.

## Risks / Trade-offs

- [Risk] Transaction boundary errors if event insertion fails.
  → *Mitigation*: The helper propagates `Result<(), String>`, ensuring the caller's transaction rolls back cleanly on error.

## Migration Plan

1. Create `domain/lake/change_event.rs` with `LakeChangeType` and `LakeChangeEvent`.
2. Implement `PostgresLakeChangeOutboxRepository::record_event_conn`.
3. Update `dataset.rs` and `lake.rs` repository implementations to use `record_event_conn`.
4. Run full test suite and boundary verifiers.
