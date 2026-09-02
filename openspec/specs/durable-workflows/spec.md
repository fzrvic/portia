# durable-workflows Specification

## Purpose
Define reliable orchestration of imports, queries, reconciliation, and transformations through deterministic Temporal workflows and focused application use cases.

## Requirements

### Requirement: Stable workflow identity and queues

The system SHALL derive one deterministic Temporal workflow identifier from each durable task identity, SHALL use that same mapping for launch, lookup, retry, and cancellation, and SHALL route general application work to `learnsql-jobs` and external dbt execution to `learnsql-dbt-runner`.

#### Scenario: Retry an accepted operation request

- **WHEN** an equivalent request is retried with the same durable task identity
- **THEN** the system addresses the same workflow identifier and avoids creating conflicting workflow ownership for that operation

#### Scenario: Cancel an accepted operation

- **WHEN** an authorized caller cancels a durable task
- **THEN** the system targets the exact workflow identifier originally derived for that task kind and identity

### Requirement: Durable job lifecycle

The system SHALL persist a workspace-scoped task projection independently of an HTTP or MCP connection and independently of Temporal history retention, and SHALL make current progress and terminal outcomes observable after worker, client, or Temporal workflow-history interruption.

#### Scenario: Client disconnects after submission

- **WHEN** the submitting client disconnects while durable work is active
- **THEN** the workflow continues and its progress or eventual outcome remains retrievable through the task projection

#### Scenario: Temporal history reaches its retention boundary

- **WHEN** a completed workflow history is no longer available from Temporal
- **THEN** the task's authorized product-facing status and terminal outcome remain retrievable for the application's configured retention period

### Requirement: Activity boundary

Temporal workflows SHALL durably capture the immutable execution command accepted for new work, and Temporal activities SHALL translate heartbeat and cancellation concerns and delegate that typed command to focused application services with explicit ports.

#### Scenario: Run an ingestion activity

- **WHEN** Temporal invokes an ingestion activity for a newly accepted workflow
- **THEN** the activity passes the workflow's typed immutable command and cancellation context to the application ingestion use case rather than rereading execution configuration from a product-facing task projection or owning persistence compensation rules itself

#### Scenario: Resume a legacy in-flight workflow

- **WHEN** an in-flight workflow created before the command-input migration invokes its existing activity payload
- **THEN** the system can complete it through a compatibility path without changing its workflow or activity identifier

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

Application use cases invoked by workflows MUST make multi-step operations idempotent where practical, MUST prevent activity redelivery from duplicating committed domain side effects, and SHALL compensate partial external state before reporting terminal failure to the task projection.

#### Scenario: Worker restarts during a multi-step operation

- **WHEN** Temporal redelivers work after interruption
- **THEN** the use case resumes, safely repeats, or compensates completed steps without duplicating committed domain resources or publishing a false successful result

#### Scenario: Completion projection fails after domain work commits

- **WHEN** domain side effects complete but recording the terminal task projection fails transiently
- **THEN** retry recovery recognizes the committed domain result and records the same terminal outcome without repeating the side effects

### Requirement: Durable task acceptance and dispatch

The system SHALL define a durable acceptance boundary for asynchronous work, SHALL ensure an accepted task is eventually dispatched to its deterministic workflow or reaches an observable terminal dispatch failure, and MUST tolerate repeated dispatch attempts.

#### Scenario: Workflow start is temporarily unavailable

- **WHEN** a task is accepted while the Temporal start request fails transiently
- **THEN** the system retains enough durable information to retry dispatch without requiring the client to recreate the task

#### Scenario: Dispatch is repeated

- **WHEN** dispatch is retried after the workflow was already started
- **THEN** the existing workflow remains authoritative and the task is not failed merely because its deterministic workflow identity already exists

### Requirement: Task projection ownership

The system SHALL keep workspace ownership, client-visible lifecycle state, progress, error summaries, domain result references, and retention in a durable control-plane task projection, and SHALL NOT require that projection to mirror Temporal activity-attempt or retry metadata.

#### Scenario: Read a task from another workspace

- **WHEN** a caller requests a task identity outside its authorized workspace scope
- **THEN** the system does not expose the task command, progress, result, or workflow metadata

#### Scenario: Activity retry occurs

- **WHEN** Temporal retries an activity without changing the product-level task outcome
- **THEN** the task projection remains stable without exposing or persisting each Temporal attempt as a new product lifecycle state
