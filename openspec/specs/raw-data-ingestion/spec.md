# raw-data-ingestion Specification

## Purpose
Define immutable Raw repository ingestion from uploads and supported external sources, including discovery, provenance, safety validation, and durable job reporting.

## Requirements

### Requirement: Immutable Raw assets

The system SHALL store each accepted import as an immutable workspace-scoped Raw asset with source metadata and one or more discovered Raw files.

#### Scenario: Inspect an imported asset

- **WHEN** an accepted import finishes successfully
- **THEN** the Raw repository exposes the asset, its files, formats, sizes, and source metadata without modifying the source payload

### Requirement: Local upload validation

The system SHALL accept supported CSV, JSON Lines, Parquet, and SQLite files, SHALL inspect ZIP archives for supported files, and MUST reject unsafe archive paths and unsupported content.

#### Scenario: Upload a supported file

- **WHEN** a user uploads a supported file within configured size limits
- **THEN** the system stores it as a Raw asset and records the discovered file

#### Scenario: Upload an unsafe archive

- **WHEN** a ZIP member attempts path traversal or otherwise violates safe-path rules
- **THEN** the system rejects the import without exposing the unsafe member

### Requirement: Kaggle discovery and import

The system SHALL provide credential-backed Kaggle dataset search and SHALL import a selected dataset only after license acknowledgement and size validation.

#### Scenario: Import a permitted Kaggle dataset

- **WHEN** configured Kaggle credentials are present, the user acknowledges the license, and the selected dataset is within the configured limit
- **THEN** the system durably imports its supported SQLite payload or a ZIP containing exactly one supported SQLite database and records Kaggle provenance

#### Scenario: Reject an ambiguous Kaggle archive

- **WHEN** a selected Kaggle archive does not contain exactly one supported SQLite database
- **THEN** the system fails the import with an explanatory error

### Requirement: Google Drive import

The system SHALL import an accessible Google Drive file by identifier through the configured integration and SHALL retain Drive source metadata on the resulting Raw asset.

#### Scenario: Import an accessible Drive file

- **WHEN** the Drive integration can retrieve a supported file for the submitted identifier
- **THEN** the system creates a Raw asset with the discovered file and Google Drive provenance

### Requirement: Durable import status

The system SHALL represent external imports as durable jobs with pending, running, completed, failed, and cancelled outcomes as applicable.

#### Scenario: Observe an asynchronous import

- **WHEN** a client starts an external Raw import
- **THEN** it receives a stable job identifier and can observe progress and the terminal result or error

### Requirement: Raw deletion safety

The system SHALL remove a Raw asset and its stored objects only when the deletion is valid for the workspace and MUST preserve referential integrity with downstream records.

#### Scenario: Delete an unreferenced Raw asset

- **WHEN** the owner deletes a Raw asset that is not protected by a downstream reference
- **THEN** the metadata and associated stored objects are removed
