## ADDED Requirements

### Requirement: Public URL import

Portia SHALL allow an authorized remote workspace user to import a supported file from a public HTTP or HTTPS URL into an immutable Raw asset. A completed asset SHALL be available to existing Raw inspection and Raw-to-Lake workflows.

#### Scenario: Import a public file

- **WHEN** a user submits a direct URL for a supported file
- **THEN** Portia SHALL expose progress and open the resulting Raw asset on completion

#### Scenario: Reject an invalid download

- **WHEN** a destination or redirect violates the outbound policy, a response exceeds configured limits, or the content is unsupported
- **THEN** Portia SHALL fail the import with a safe error and SHALL NOT expose a partial asset

#### Scenario: Return to an in-flight import

- **WHEN** a user leaves the import panel and returns to the same workspace during the session
- **THEN** Portia SHALL resume presenting the job without submitting a second import
