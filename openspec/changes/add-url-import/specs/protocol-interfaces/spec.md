## ADDED Requirements

### Requirement: URL import HTTP and MCP parity

HTTP and MCP SHALL use the same application service for authorized URL import submission and workspace-scoped status retrieval. Both SHALL respect the server availability setting and SHALL omit the submitted URL from returned job data.

#### Scenario: Submit over HTTP and inspect through MCP

- **WHEN** an authorized user submits a valid URL over HTTP and checks the job through MCP in the same workspace
- **THEN** HTTP SHALL acknowledge acceptance with a job identity and MCP SHALL return the same job state

#### Scenario: Check a job in another workspace

- **WHEN** a caller requests the status of a job outside the requested workspace
- **THEN** the interface SHALL return its protocol-appropriate not-found outcome without exposing job data
