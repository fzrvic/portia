## Why

Durable operations currently duplicate immutable task configuration and lifecycle state between PostgreSQL job records and Temporal workflow histories, while activities receive only a job identifier and reread configuration from PostgreSQL. This obscures ownership, creates inconsistent task and workflow identity handling, and makes PostgreSQL repositories responsible for both product-facing task projections and Temporal execution recovery.

## What Changes

- Make each Temporal workflow input the authoritative immutable execution command for newly accepted Raw import, Lake ingestion, dataset reconciliation, query execution, workspace Lake refresh, and dbt materialization work.
- Keep PostgreSQL as the durable control-plane projection for workspace-scoped authorization, stable client reads, progress, domain result references, terminal outcomes, retention, and relational integrity.
- Define an application-owned task projection boundary that records product lifecycle state without mirroring Temporal retry, attempt, or operational metadata.
- Make task identity and its exact Temporal workflow identity a shared typed mapping used by HTTP, MCP, launch, lookup, and cancellation paths.
- Preserve existing workflow and activity identifiers, task queues, HTTP paths and response schemas, OpenAPI contracts, MCP tools/resources/task behavior, browser behavior, and storage layouts.
- Add reliable acceptance and dispatch semantics so a task is not left indefinitely queued when Temporal start fails, and retries with the same task identity do not create conflicting workflows.
- Migrate incrementally with compatibility reads for existing PostgreSQL-backed jobs and in-flight workflows; do not destructively remove historical job data as part of the initial rollout.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `durable-workflows`: Clarify ownership of immutable execution commands, product-facing task projections, deterministic task/workflow identity, acceptance, recovery, and idempotency.
- `protocol-interfaces`: Require HTTP and MCP task lookup and cancellation to use the same durable task identity and continue exposing stable task outcomes independently of Temporal retention.

## Impact

- **Bounded contexts:** Durable workflow coordination across Raw ingestion, Lake catalog, dataset reconciliation, query execution, data-environment refresh, and dbt transformation; their domain behavior and data-plane outputs remain unchanged.
- **Application/API code:** Task submission services, workflow launch ports, task projection ports, Temporal workflow inputs and activity adapters, worker composition, HTTP task routes, and MCP task polling/cancellation are affected.
- **Temporal:** Workflow input payloads and activity input mapping change for new executions. Existing workflow IDs, workflow/activity type names, task queues, retry budgets, and the Python dbt runner wire contract remain compatibility contracts.
- **Persistence and migrations:** Existing job tables remain available during rollout. A forward-only migration may introduce a shared projection/outbox structure or additive columns after the design is validated; applied migrations will not be rewritten and destructive table drops are excluded from this change.
- **HTTP/OpenAPI/browser:** No intended external contract or browser UI change. Existing response fields, status values, routes, polling behavior, and query result limits remain stable, so OpenAPI changes should be unnecessary unless verification exposes an undocumented mismatch.
- **MCP:** Internal task lookup and cancellation change materially, including correction of workflow-ID mapping, but tool/resource schemas, authentication, transport, durable-task behavior, and the 55-second synchronous query fallback remain stable.
- **Storage and side effects:** S3-compatible layouts, DuckLake catalogs, environment database layouts, dbt artifacts, and provider behavior do not change. Existing idempotency and compensation protections must be retained when activities are retried.
- **Rollout/rollback:** Deploy additive readers and writers before switching new workflow inputs. Rollback must restore the prior submission/activity path without losing task projections or requiring workflow-ID changes.
