# query-execution Specification

## Purpose
Define durable, backend-authoritative, read-only SQL execution with bounded typed results, lifecycle persistence, cancellation, history, and live status delivery.

## Requirements

### Requirement: Durable SQL submission

The system SHALL accept non-empty SQL for an environment owned by the selected workspace, persist an execution identity, and schedule backend execution durably.

#### Scenario: Submit valid SQL

- **WHEN** a client submits non-empty SQL to a valid workspace environment
- **THEN** the system returns an execution identifier before or while durable execution proceeds

### Requirement: Read-only backend authority

The system MUST execute user SQL on the backend against the selected environment in read-only mode and MUST NOT rely on browser-side database execution or client-authored telemetry.

#### Scenario: Attempt a write statement

- **WHEN** submitted SQL attempts to mutate the selected environment
- **THEN** execution fails without changing the environment database

### Requirement: Bounded typed result

The system SHALL return column metadata and JSON-compatible typed values, SHALL expose at most 1,000 rows for preview execution, and SHALL indicate when additional rows were truncated.

#### Scenario: Query more than the preview limit

- **WHEN** a successful query produces more than 1,000 rows
- **THEN** the persisted response contains the first 1,000 rows and sets the truncation indicator

### Requirement: Execution lifecycle

The system SHALL expose pending, running, completed, failed, and cancelled execution states with timestamps and a result or explanatory error appropriate to the terminal state.

#### Scenario: Execution fails

- **WHEN** the SQL engine returns an execution error
- **THEN** the execution becomes failed and its error is available through execution retrieval

### Requirement: Cancellation

The system SHALL accept cancellation of an active execution, propagate cancellation to the running engine through an application-owned abstraction, and persist the cancelled outcome.

#### Scenario: Cancel a running query

- **WHEN** a client cancels an active execution
- **THEN** the backend interrupts it where possible and the execution reaches cancelled rather than completed status

### Requirement: Retrieval, history, and events

The system SHALL provide workspace-scoped execution history, individual execution retrieval, result retrieval, and server-sent status events without changing their existing response contracts.

#### Scenario: Follow an execution

- **WHEN** a client polls or subscribes to an execution it owns
- **THEN** it observes lifecycle updates and can retrieve the completed result or terminal error
