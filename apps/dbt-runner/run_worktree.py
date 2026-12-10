"""Private temporary-worktree lifecycle for one dbt run."""

import tempfile
from contextlib import contextmanager
from collections.abc import Iterator
from pathlib import Path


class TemporaryWorktreeFactory:
    @contextmanager
    def create(self) -> Iterator[Path]:
        with tempfile.TemporaryDirectory(prefix="portia-dbt-") as directory:
            yield Path(directory)
