"""Registered Temporal workflow classes for portia-orchestrator."""

from .smoke import OrchestratorSmokeWorkflow

WORKFLOWS = [OrchestratorSmokeWorkflow]

__all__ = ["OrchestratorSmokeWorkflow", "WORKFLOWS"]
