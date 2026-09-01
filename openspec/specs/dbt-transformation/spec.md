# dbt-transformation Specification

## Purpose
Define governed dbt projects, versioned SQL models, controlled materialization, tests, Lake promotion, provenance, cancellation, failure recovery, and retention.

## Requirements

### Requirement: Versioned dbt project and model definitions

The system SHALL manage workspace dbt projects and SQL models as validated definitions whose edits create immutable revisions used by materialization runs.

#### Scenario: Update a model

- **WHEN** a user changes a valid model definition
- **THEN** the system records a new revision without rewriting the definition captured by an existing run

### Requirement: Controlled model configuration

The system SHALL validate project paths, model names, Lake target names, supported materialization modes, controlled SQL/Jinja constructs, tests, and incremental unique-key configuration before execution.

#### Scenario: Configure accepted-values testing

- **WHEN** a model defines an `accepted_values` test with between 1 and 1,000 valid scalar values
- **THEN** the definition is eligible for a run

#### Scenario: Configure unsafe incremental behavior

- **WHEN** an incremental model lacks a valid unique key or uses an unsupported configuration
- **THEN** the system rejects the model definition or run before promotion

### Requirement: Durable materialization run

The system SHALL allow at most one active dbt materialization per workspace and SHALL execute an immutable run request on the dedicated dbt runner queue.

#### Scenario: Start a run

- **WHEN** no workspace dbt run is active and a valid project/model revision is selected
- **THEN** the system creates a durable run and invokes the external runner for that immutable revision

#### Scenario: Start a competing run

- **WHEN** another dbt materialization is already active for the workspace
- **THEN** the system rejects or conflicts the competing start

### Requirement: dbt build and test outcome

The runner SHALL execute the selected model through dbt build semantics, capture run artifacts, and SHALL promote output only when the build and configured tests succeed.

#### Scenario: A model test fails

- **WHEN** dbt reports a failed configured test
- **THEN** the run fails and the prior Lake table remains authoritative

### Requirement: Atomic Lake promotion and provenance

The system SHALL promote successful model output into the Lake with project, model, revision, and run provenance and MUST preserve or restore the prior Lake table if registration or finalization fails.

#### Scenario: Promotion succeeds

- **WHEN** build artifacts are valid and Lake promotion and registration complete
- **THEN** the new table is visible with dbt provenance and dataset refresh is requested where needed

#### Scenario: Registration fails after table swap

- **WHEN** the physical Lake promotion occurs but metadata registration fails
- **THEN** the system rolls back to the prior Lake table where possible and reports a failed run

### Requirement: Cancellation and timeout recovery

The system SHALL propagate cancellation and heartbeat timeout outcomes across the Rust workflow and external runner and SHALL leave the prior promoted Lake state intact.

#### Scenario: Cancel an active dbt run

- **WHEN** a client cancels an active materialization
- **THEN** runner work is stopped or abandoned, the run becomes cancelled, and incomplete output is not promoted

### Requirement: Artifact retention

The system SHALL retain current definitions and required run references while removing expired dbt run artifacts and obsolete drafts according to the configured retention policy.

#### Scenario: Apply retention

- **WHEN** an artifact is older than the retention window and is not required by current state
- **THEN** the system removes the expired artifact without invalidating current project or run metadata
