# workspace-management Specification

## Purpose
Define how LearnSQL owns, validates, discovers, and removes user workspaces while keeping all workspace-scoped data and execution resources isolated.

## Requirements

### Requirement: Workspace discovery and creation

The system SHALL list the current user's workspaces and SHALL create a workspace only when its trimmed name is non-empty and no longer than 255 characters.

#### Scenario: Create a valid workspace

- **WHEN** the current user submits a valid workspace name
- **THEN** the system persists and returns a workspace owned by that user

#### Scenario: Reject an invalid workspace name

- **WHEN** the current user submits an empty name or a name longer than 255 characters
- **THEN** the system rejects the request without creating a workspace

### Requirement: Default workspace bootstrap

The system SHALL ensure that a user without a workspace can obtain a usable default workspace through the normal workspace bootstrap flow.

#### Scenario: Bootstrap an empty account

- **WHEN** workspace discovery runs for a user who owns no workspaces
- **THEN** the system creates or returns a default workspace that can be selected immediately

### Requirement: Workspace-scoped access

The system MUST resolve environments, repository records, executions, datasets, and dbt resources within the selected workspace and MUST reject cross-workspace identifiers.

#### Scenario: Use an identifier from another workspace

- **WHEN** a request addresses a child resource through a workspace that does not own it
- **THEN** the system does not expose or mutate that child resource

### Requirement: Workspace deletion and cleanup

The system SHALL delete a workspace together with its workspace-scoped control-plane metadata and SHALL request cleanup of its Raw objects, Lake catalog, and environment database files.

#### Scenario: Delete an existing workspace

- **WHEN** the owner deletes an existing workspace
- **THEN** its dependent metadata is removed and its workspace-scoped data-plane resources are cleaned up

#### Scenario: Delete an unknown workspace

- **WHEN** the user requests deletion of a workspace that does not exist in their scope
- **THEN** the system reports that the workspace was not found
