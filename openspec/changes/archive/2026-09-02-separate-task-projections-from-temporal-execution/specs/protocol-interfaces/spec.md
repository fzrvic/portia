## MODIFIED Requirements

### Requirement: HTTP and MCP use-case parity

HTTP and MCP interfaces that expose the same application use case SHALL share domain validation, durable task identity, workflow dispatch, task projection lookup, and cancellation behavior while preserving protocol-specific request, response, authentication, transport, and error forms.

#### Scenario: Create a dataset through either protocol

- **WHEN** equivalent valid dataset input is submitted through HTTP or MCP
- **THEN** both paths invoke the same durable dataset behavior and expose the same underlying task identity in their established response forms

#### Scenario: Cancel a task through either protocol

- **WHEN** an authorized caller cancels the same active task through HTTP or MCP
- **THEN** both paths target the task's exact deterministic Temporal workflow and expose the resulting product lifecycle through their established response forms

## ADDED Requirements

### Requirement: Stable task retrieval independent of workflow retention

HTTP and MCP task reads SHALL obtain workspace-scoped product status, progress, errors, and terminal result references from the durable task projection and SHALL preserve their established serialized fields and status values when Temporal workflow history is unavailable.

#### Scenario: Read a completed task after workflow-history expiration

- **WHEN** an authorized HTTP or MCP client retrieves a completed task whose Temporal history has expired
- **THEN** the interface returns the retained product-facing terminal outcome in its established response shape

#### Scenario: Temporal is unavailable during a historical task read

- **WHEN** an authorized client reads a retained terminal task while Temporal is unavailable
- **THEN** the read succeeds from the task projection without requiring a live workflow query

### Requirement: Exact workflow cancellation mapping

The MCP durable-task cancellation path MUST use the same task-kind-to-workflow-identity mapping as workflow launch and MUST preserve protocol-appropriate not-found, already-terminal, and cancellation error semantics.

#### Scenario: Cancel a Raw import task

- **WHEN** an MCP client cancels an active Kaggle or Google Drive import task
- **THEN** the server requests cancellation of the exact workflow identifier created when that import was launched

#### Scenario: Cancel an already terminal task

- **WHEN** an MCP client requests cancellation after the projected task outcome is terminal
- **THEN** the server does not replace the retained terminal outcome with an inconsistent cancellation state
