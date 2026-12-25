## ADDED Requirements

### Requirement: Durable URL import acceptance and recovery

Portia SHALL persist the workspace-scoped URL import job and its dispatch intent together before acknowledging acceptance. Each accepted job SHALL have a stable workflow identity and at most one published Raw asset.

#### Scenario: Restart after acceptance

- **WHEN** the API restarts after accepting an import and before dispatch
- **THEN** Portia SHALL dispatch the job from persisted state

#### Scenario: Retry after asset publication

- **WHEN** a worker retries a job whose Raw asset was already published
- **THEN** Portia SHALL recover the existing asset and complete the same job without creating a duplicate

#### Scenario: Terminal failure or cancellation

- **WHEN** processing fails permanently or is cancelled internally
- **THEN** Portia SHALL clean staging data, reconcile partial writes, and expose the final job outcome
