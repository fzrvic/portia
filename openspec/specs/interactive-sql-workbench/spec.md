# interactive-sql-workbench Specification

## Purpose
Define the browser workbench experience for selecting context, authoring and executing SQL, inspecting schemas and results, and operating repository workflows.

## Requirements

### Requirement: Workspace and environment context

The workbench SHALL let the user discover, create, select, and delete workspaces and select or create a DuckDB or SQLite environment for workspace-scoped operations.

#### Scenario: Select an environment

- **WHEN** the user selects a workspace environment
- **THEN** the editor, schema browser, repository actions, and query submissions use that workspace and environment context

### Requirement: SQL authoring and submission

The workbench SHALL provide a Monaco SQL editor, submit the current SQL to the backend, support the established keyboard shortcut, and display active execution controls.

#### Scenario: Execute from the editor

- **WHEN** the user submits non-empty SQL using the execute control or `Ctrl+Enter`
- **THEN** the workbench starts backend execution and displays its active state

### Requirement: Query result presentation

The workbench SHALL render returned columns and rows, distinguish loading, failed, cancelled, and completed states, and disclose result truncation.

#### Scenario: Render a truncated result

- **WHEN** a completed execution reports that its result was truncated
- **THEN** the table displays the available rows together with a visible truncation indication

### Requirement: Execution observation and history

The workbench SHALL combine polling with available server-sent execution updates, allow active cancellation, list prior executions, and restore a selected historical SQL statement and result state.

#### Scenario: Reopen a historical execution

- **WHEN** the user selects an execution from history
- **THEN** the workbench loads its SQL and displays the available result or terminal error

### Requirement: Schema and repository browsing

The workbench SHALL display the selected environment schema and provide Raw, Lake, and Dataset repository views with their supported import, inspection, editing, and deletion actions.

#### Scenario: Inspect a relation

- **WHEN** the user expands an environment relation in the schema sidebar
- **THEN** the workbench shows its columns and provides the provider-appropriate SQL relation name

### Requirement: Save query output

The workbench SHALL allow an eligible completed query result to be saved under a validated Lake table name and optionally associated with a dataset.

#### Scenario: Save and attach a result

- **WHEN** the user saves a completed result and selects a dataset
- **THEN** the workbench starts the backend save operation and reflects the resulting Lake and dataset refresh state

### Requirement: External import workflows

The repository UI SHALL expose configured Kaggle search/import and Google Drive import flows and SHALL display their durable progress and errors.

#### Scenario: Follow a Kaggle import

- **WHEN** the user starts an eligible Kaggle import
- **THEN** the workbench shows the durable job state until completion, failure, or cancellation
