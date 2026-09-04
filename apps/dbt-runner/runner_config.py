"""Validated process-level configuration for the dbt runner."""

import os


def configured_metrics_port(value: str | None = None) -> int:
    metrics_port = int(
        value if value is not None else os.environ.get("PROMETHEUS_METRICS_PORT", "9100")
    )
    if not 1 <= metrics_port <= 65535:
        raise ValueError("PROMETHEUS_METRICS_PORT must be between 1 and 65535")
    return metrics_port
