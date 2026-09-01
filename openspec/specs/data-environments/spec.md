# data-environments Specification

## Purpose
Define workspace query environments, provider validation, stable database provisioning, provider-neutral schema inspection, and consistency on provisioning failure.

## Requirements

### Requirement: Supported environment providers

The system SHALL support DuckDB and SQLite file-backed environments and SHALL reject unsupported provider identifiers.

#### Scenario: Create a supported environment

- **WHEN** a user requests an environment with provider `DUCKDB` or `SQLITE` and a valid name
- **THEN** the system provisions the corresponding file-backed environment

#### Scenario: Request an unsupported provider

- **WHEN** a provider other than the supported provider types is requested
- **THEN** the system rejects the request without persisting an unusable environment

### Requirement: Stable database location

The system SHALL assign each environment a stable backend-owned database location and SHALL persist that location only as part of successful provisioning.

#### Scenario: Provisioning succeeds

- **WHEN** the environment database is created successfully
- **THEN** the environment metadata references its stable database file

#### Scenario: Provisioning fails

- **WHEN** the database file cannot be provisioned or finalized
- **THEN** the system does not leave environment metadata that claims a usable database exists

### Requirement: Default environments

The system SHALL provision a default DuckDB environment and a default SQLite environment for a newly initialized workspace.

#### Scenario: Initialize a workspace

- **WHEN** workspace provisioning completes
- **THEN** the workspace exposes one usable environment of each supported provider

### Requirement: Provider-neutral schema inspection

The system SHALL inspect a selected environment and return relation and column metadata in a shared schema representation independent of the underlying SQL driver.

#### Scenario: Inspect DuckDB or SQLite

- **WHEN** a client requests the selected environment schema
- **THEN** the response uses the same table-and-column contract while reporting provider-derived names and data types

### Requirement: Legacy environment maintenance

The system SHALL identify obsolete local browser-era environment records during startup maintenance and replace or remove them without exposing legacy providers as current choices.

#### Scenario: Start with legacy environment metadata

- **WHEN** startup reconciliation finds a legacy local environment representation
- **THEN** the system migrates the workspace toward supported backend-owned environments and removes the obsolete record
