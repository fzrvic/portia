"""Temporal namespace and task queue constants shared across Portia."""

TEMPORAL_NAMESPACE = "default"
RUST_TASK_QUEUE = "portia-jobs"
PYTHON_TASK_QUEUE = "portia-jobs-py-v1"
DBT_RUNNER_TASK_QUEUE = "portia-dbt-runner"

# The Python orchestrator must never poll the legacy Rust queue or the dedicated dbt runner queue.
FORBIDDEN_ORCHESTRATOR_QUEUES = frozenset({RUST_TASK_QUEUE, DBT_RUNNER_TASK_QUEUE})
