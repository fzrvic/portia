## Why

Currently, the application layer uses intermediary `*Record` DTO structs (`DatasetRecord`, `LakeTableRecord`, `RawAssetRecord`, `RawFileRecord`) across application ports and repository traits. While these records served as transitional shims during domain model promotion, maintaining both anemic `*Record` structs and rich Domain Entities creates ceremonial boilerplate, double maintenance across layer conversions, and weakens type-safety guarantees in application services.

Transitioning application repository traits (`DatasetRepository`, `LakeRepository`, `RawRepository`) to directly accept and return rich Domain Entities (`Dataset`, `LakeTable`, `RawAsset`, `RawFile`) simplifies the architecture from a 4-tier model to a clean 3-tier DDD architecture (`PostgreSQL Row <-> Domain Entity <-> Delivery DTO`).

## What Changes

- **Update Application Port Repository Signatures**:
  - `DatasetRepository`: Update methods (`list`, `find`, `create`, `update`) to accept and return `domain::datasets::Dataset` and `DatasetName` directly.
  - `LakeRepository`: Update methods to accept and return `domain::lake::LakeTable` and `LakeProducer` directly.
  - `RawRepository`: Update methods to accept and return `domain::raw_assets::RawAsset` and `domain::raw_assets::RawFile` directly.
- **Deprecate / Remove Intermediary `*Record` Types**:
  - Remove redundant `DatasetRecord`, `LakeTableRecord`, and `RawAssetRecord` DTOs from `application::ports`.
  - Maintain specialized query projection records (e.g. `KaggleSearchResultRecord`) where no single domain aggregate applies.
- **Update Infrastructure Repositories & Delivery Mappers**:
  - Update `infrastructure::postgres` repositories to map directly between PostgreSQL rows and Domain Entities.
  - Update HTTP route handlers and MCP tools to map directly between Domain Entities and public API Response DTOs.
- **Verification**:
  - Ensure all architecture boundary verifications pass with 0 forbidden imports.
  - Verify complete unit and integration test suites (`cargo test --all-targets`, `python3 apps/api/tests/verify_architecture_boundaries.py`).

## Capabilities

### New Capabilities
<!-- Internal architectural modernization; no new external capabilities introduced -->

### Modified Capabilities
<!-- No requirement changes to external specs -->

## Impact

- **Affected Code**: `apps/api/src/application/ports/`, `apps/api/src/application/`, `apps/api/src/infrastructure/postgres/`, `apps/api/src/routes/`, `apps/api/src/mcp/`.
- **APIs & MCP**: No changes to HTTP endpoints, OpenAPI schemas, status codes, or MCP tools. Public response shapes remain identical.
- **Database**: No schema migrations required.
