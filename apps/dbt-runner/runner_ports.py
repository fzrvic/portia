"""Structural ports and immutable values for dbt run execution."""

from contextlib import AbstractContextManager
from dataclasses import dataclass
from pathlib import Path
from typing import Protocol
from uuid import UUID

from runner_contracts import RunRequest


@dataclass(frozen=True)
class ProcessResult:
    stdout: bytes
    stderr: bytes
    returncode: int
    timed_out: bool = False


@dataclass(frozen=True)
class MaterializationArtifacts:
    relation_name: str
    target_database: Path
    manifest: Path
    run_results: Path
    logs: Path


@dataclass(frozen=True)
class PublishedArtifacts:
    relation_name: str
    target_database_path: str
    manifest_key: str
    run_results_key: str
    logs_key: str

    def to_payload(self) -> dict[str, str]:
        return {
            "relation_name": self.relation_name,
            "target_database_path": self.target_database_path,
            "manifest_key": self.manifest_key,
            "run_results_key": self.run_results_key,
            "logs_key": self.logs_key,
        }


class RevisionHydrator(Protocol):
    def hydrate(self, request: RunRequest, worktree: Path) -> None: ...


class LakeInputStager(Protocol):
    def stage(
        self, workspace_id: UUID, target_database: Path, worktree: Path
    ) -> list[str]: ...


class DbtProcessRunner(Protocol):
    async def run(self, command: list[str]) -> ProcessResult: ...


class ArtifactPublisher(Protocol):
    def publish(
        self,
        artifacts: MaterializationArtifacts,
        workspace_id: UUID,
        run_id: UUID,
    ) -> PublishedArtifacts: ...


class WorktreeFactory(Protocol):
    def create(self) -> AbstractContextManager[Path]: ...
