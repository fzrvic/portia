# lake-catalog Specification

## Purpose
Define the governed Lake catalog, including typed table imports, query-result persistence, schema metadata, lineage, deletion, and failure compensation.

## Requirements

### Requirement: Validated Lake table identity

The system SHALL represent each Lake table with a workspace-unique validated name containing only letters, digits, and underscores and no more than 255 characters.

#### Scenario: Request an invalid Lake name

- **WHEN** an import or save request supplies a Lake name outside the allowed form
- **THEN** the system rejects the request before creating catalog or storage state

### Requirement: Raw-to-Lake import

The system SHALL durably import supported Raw files into the workspace Lake and SHALL register every resulting table with row count, typed relation schema, and source relation when one exists.

#### Scenario: Import a tabular Raw file

- **WHEN** a user selects a supported Raw file and a valid target name
- **THEN** the job creates and registers the corresponding Lake table with schema and row-count metadata

#### Scenario: Import a SQLite database

- **WHEN** the selected Raw file is SQLite and exposes multiple relations
- **THEN** the system imports the eligible relations as separately identified Lake tables and records their source relations

### Requirement: Import compensation

The system MUST compensate catalog, persistence, and object-storage changes when a Lake import fails after partial progress.

#### Scenario: Registration fails after physical import

- **WHEN** a table is created in the Lake but its control-plane registration cannot be completed
- **THEN** the system removes partial state where possible and reports a failed job rather than a successful partial import

### Requirement: Save query result to Lake

The system SHALL allow the result of a completed query execution to be saved as a validated Lake table and MAY attach it to a selected dataset as part of the use case.

#### Scenario: Save a completed result

- **WHEN** a completed execution with persisted result data is saved under an available Lake name
- **THEN** the system exports, imports, registers, and exposes the table with query lineage

#### Scenario: Save an ineligible execution

- **WHEN** the execution is missing, incomplete, failed, cancelled, or lacks a persisted result
- **THEN** the system rejects the save without creating a Lake table

### Requirement: Lake catalog inspection

The system SHALL list workspace Lake tables and expose their identifiers, names, schemas, row counts, creation metadata, and available provenance without leaking adapter-specific handles.

#### Scenario: List Lake tables

- **WHEN** a client reads the workspace Lake catalog
- **THEN** it receives the registered business metadata in the existing serialized response shape

### Requirement: Lake table deletion

The system SHALL delete a Lake table through a coordinated operation that removes its catalog data and control-plane registration while preserving dataset consistency.

#### Scenario: Delete a Lake table used by a dataset

- **WHEN** deletion changes dataset membership
- **THEN** the system records the membership change and schedules the required environment refresh
