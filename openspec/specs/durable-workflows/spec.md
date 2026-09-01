# durable-workflows Specification

## Purpose
Define reliable orchestration of imports, queries, reconciliation, and transformations through deterministic Temporal workflows and focused application use cases.

## Requirements

### Requirement: Stable workflow identity and queues

The system SHALL assign deterministic workflow identifiers to durable operations and SHALL route general application work to `learnsql-jobs` and external dbt execution to `learnsql-dbt-runner`.

#### Scenario: Retry an accepted operation request

- **WHEN** an equivalent request is retried with the same durable operation identity
- **THEN** the system avoids creating conflicting workflow ownership for that operation

### Requirement: Durable job lifecycle

The system SHALL persist job or execution state independently of an HTTP or MCP connection and SHALL make terminal outcomes observable after worker or client interruption.

#### Scenario: Client disconnects after submission

- **WHEN** the submitting client disconnects while durable work is active
- **THEN** the workflow continues and its eventual outcome remains retrievable

### Requirement: Activity boundary

Temporal activities SHALL translate heartbeat and cancellation concerns and delegate business orchestration to focused application services with explicit ports.

#### Scenario: Run an ingestion activity

- **WHEN** Temporal invokes Lake ingestion
- **THEN** the activity passes the job identity and cancellation context to the application ingestion use case rather than owning persistence compensation rules itself

### Requirement: Retry and heartbeat policy

The system SHALL use bounded retry and heartbeat policies appropriate to each workflow and SHALL avoid automatically retrying external dbt execution when doing so could duplicate expensive or unsafe work.

#### Scenario: General activity fails transiently

- **WHEN** a retryable general activity fails within its configured limits
- **THEN** Temporal may retry it using the configured policy

#### Scenario: External dbt activity fails

- **WHEN** the external dbt runner activity fails or loses its heartbeat
- **THEN** the workflow records the failure without automatic activity retry and performs defined cleanup or rollback

### Requirement: Serialized and coalesced workspace refresh

The system SHALL prevent concurrent environment refresh swaps for the same workspace and MAY coalesce pending source revisions into the next safe refresh.

#### Scenario: A refresh is already active

- **WHEN** another Lake or dataset change requests refresh for that workspace
- **THEN** the system records or coalesces the newer revision without running conflicting file swaps

### Requirement: Workflow recovery and compensation

Application use cases invoked by workflows MUST make multi-step operations idempotent where practical and SHALL compensate partial external state before reporting terminal failure.

#### Scenario: Worker restarts during a multi-step operation

- **WHEN** Temporal redelivers work after interruption
- **THEN** the use case resumes, safely repeats, or compensates completed steps without publishing a false successful result
