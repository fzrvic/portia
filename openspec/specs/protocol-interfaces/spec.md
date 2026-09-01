# protocol-interfaces Specification

## Purpose
Define compatible HTTP/OpenAPI and MCP access to LearnSQL capabilities, including authentication, resources, durable tasks, error semantics, and destructive safeguards.

## Requirements

### Requirement: HTTP contract stability

The system SHALL expose workspace, environment, Raw, Lake, dataset, query, and dbt use cases through the existing HTTP routes and serialized response shapes documented by the OpenAPI contract and API tests.

#### Scenario: Invoke an existing HTTP use case

- **WHEN** a compatible client sends a valid request to a documented endpoint
- **THEN** the response preserves the established status, field names, enum values, and error semantics

### Requirement: MCP authentication and request protection

The MCP server SHALL be disabled without configured credentials and, when enabled, MUST require the configured bearer token and enforce configured host and origin protections.

#### Scenario: Connect without valid credentials

- **WHEN** an MCP client omits or supplies an invalid bearer token
- **THEN** the server rejects the connection without exposing LearnSQL data or tools

### Requirement: MCP resources and templates

The MCP server SHALL expose workspace-scoped JSON resources and resource templates for discoverable workspaces, environments, schemas, repository records, and execution history.

#### Scenario: Read a declared MCP resource

- **WHEN** an authenticated client resolves a supported resource URI within its scope
- **THEN** the server returns the corresponding JSON representation or the protocol-appropriate not-found error

### Requirement: HTTP and MCP use-case parity

HTTP and MCP interfaces that expose the same application use case SHALL share domain validation and orchestration while preserving protocol-specific request, response, and error forms.

#### Scenario: Create a dataset through either protocol

- **WHEN** equivalent valid dataset input is submitted through HTTP or MCP
- **THEN** both paths invoke the same durable dataset behavior and expose its resulting job identity in their established forms

### Requirement: MCP query task behavior

The MCP server SHALL use durable MCP tasks when the client advertises task support and SHALL otherwise wait synchronously for no more than 55 seconds before returning a retrievable execution resource when work remains active.

#### Scenario: Legacy client query exceeds the synchronous window

- **WHEN** a client without task support starts a query that remains active after 55 seconds
- **THEN** the tool returns an execution resource URI instead of holding the connection indefinitely

### Requirement: Destructive MCP confirmation

MCP tools that permanently delete workspaces, Raw assets, Lake tables, datasets, dbt projects, or dbt models MUST require `confirm: true` and an expected name that exactly matches the current entity name.

#### Scenario: Confirmation name does not match

- **WHEN** a destructive tool receives confirmation with a different expected name
- **THEN** it rejects the deletion without mutating the entity

### Requirement: MCP transport compatibility

The MCP server SHALL support its configured Streamable HTTP behavior, including the established stateless default and supported legacy-session compatibility.

#### Scenario: Use a supported transport mode

- **WHEN** an authenticated client negotiates an enabled MCP session mode
- **THEN** the server processes requests without changing tool or resource contracts
