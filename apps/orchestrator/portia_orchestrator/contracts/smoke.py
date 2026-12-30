"""Smoke workflow and activity contracts for isolated Python worker verification."""
from __future__ import annotations

from dataclasses import dataclass

SMOKE_WORKFLOW_NAME = "OrchestratorSmokeWorkflow"
SMOKE_ECHO_ACTIVITY_NAME = "portia.orchestrator.smoke.echo"


@dataclass(frozen=True)
class SmokeWorkflowInput:
    message: str


@dataclass(frozen=True)
class SmokeEchoInput:
    workflow_id: str
    message: str


@dataclass(frozen=True)
class SmokeEchoOutput:
    echoed_message: str
    worker_identity: str
    task_queue: str


@dataclass(frozen=True)
class SmokeWorkflowOutput:
    workflow_id: str
    task_queue: str
    message: str
    echoed_message: str
    worker_identity: str
    completed_at: str
