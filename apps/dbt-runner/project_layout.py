"""Enforce the small, platform-owned dbt project surface in a runner worktree."""

import shutil
from pathlib import Path


def enforce_project_layout(directory: Path) -> None:
    """Keep only model SQL from a stored revision before runner configuration."""
    models = directory / "models"
    for entry in directory.iterdir():
        if entry != models:
            if entry.is_dir():
                shutil.rmtree(entry)
            else:
                entry.unlink()
    if not models.exists():
        models.mkdir()
    for entry in models.rglob("*"):
        if entry.is_file() and entry.suffix.lower() != ".sql":
            entry.unlink()
