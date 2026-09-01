# dataset-reconciliation Specification

## Purpose
Define dataset membership as a governed projection of Lake tables and its atomic reconciliation into every queryable workspace environment.

## Requirements

### Requirement: Dataset lifecycle and membership

The system SHALL create, update, list, and delete workspace datasets with validated names and memberships that refer only to Lake tables in the same workspace.

#### Scenario: Create a dataset

- **WHEN** a user submits a valid dataset name and existing workspace Lake table identifiers
- **THEN** the system persists the dataset membership and starts reconciliation

#### Scenario: Reject foreign membership

- **WHEN** a membership refers to a missing or different-workspace Lake table
- **THEN** the system rejects the change without publishing an invalid dataset revision

### Requirement: Durable dataset changes

The system SHALL expose dataset create, update, and delete operations as durable jobs whose terminal state reflects reconciliation success or failure.

#### Scenario: Observe dataset creation

- **WHEN** a dataset creation request is accepted
- **THEN** the client receives a job identifier and can retrieve the completed dataset or a terminal error

### Requirement: Provider-specific projections

The system SHALL project each dataset membership into every supported workspace environment while preserving a provider-neutral membership model.

#### Scenario: Reconcile into DuckDB

- **WHEN** a dataset containing a Lake table is reconciled to DuckDB
- **THEN** the table is queryable as a relation within the dataset schema

#### Scenario: Reconcile into SQLite

- **WHEN** the same membership is reconciled to SQLite
- **THEN** the table is queryable using the flattened `dataset__table` relation name

### Requirement: Atomic environment replacement

The system MUST build reconciled environment databases in staging and atomically replace stable database files, retaining enough rollback state to restore a prior file after a partial failure.

#### Scenario: A later environment swap fails

- **WHEN** one environment has been replaced and a subsequent environment cannot be replaced
- **THEN** the system restores previously swapped environments where possible and does not acknowledge the revision as fully applied

### Requirement: Scoped refresh behavior

The system SHALL support full-workspace and targeted dataset refresh scopes and MUST preserve unaffected dataset projections during a targeted refresh.

#### Scenario: Refresh one dataset

- **WHEN** a targeted refresh is requested for a dataset that still exists
- **THEN** only that dataset projection is rebuilt while other dataset relations remain available

#### Scenario: Reconcile a deletion

- **WHEN** a deleted or unknown dataset can no longer supply targeted membership
- **THEN** the system performs the full reconciliation needed to remove stale relations

### Requirement: Revision acknowledgement

The system SHALL serialize refreshes per workspace, record the applied revision, and acknowledge source changes only after all required environment replacements succeed.

#### Scenario: Complete a refresh

- **WHEN** all supported environments have accepted a revision
- **THEN** the refresh job completes and the corresponding change notifications are acknowledged
