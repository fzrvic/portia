"""Static boundary tests ensuring database/IO isolation across orchestrator packages."""
from __future__ import annotations

import ast
import sys
import unittest
from pathlib import Path

PACKAGE_ROOT = Path(__file__).resolve().parents[1] / "portia_orchestrator"
DB_MODULES = frozenset({"asyncpg", "psycopg", "psycopg2", "sqlalchemy", "sqlite3"})
WORKFLOW_FORBIDDEN_MODULES = frozenset({"os", "socket", "subprocess", "urllib", "http"}) | DB_MODULES


def _imported_root_modules(path: Path) -> set[str]:
    tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    roots: set[str] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                roots.add(alias.name.split(".", 1)[0])
        elif isinstance(node, ast.ImportFrom):
            if node.level == 0 and node.module:
                roots.add(node.module.split(".", 1)[0])
    return roots


class OrchestratorBoundaryTests(unittest.TestCase):
    def test_database_imports_restricted_to_dispatch(self) -> None:
        violations: list[str] = []
        for py_file in sorted(PACKAGE_ROOT.rglob("*.py")):
            rel = py_file.relative_to(PACKAGE_ROOT)
            if rel.parts[0] == "dispatch":
                continue
            bad = _imported_root_modules(py_file) & DB_MODULES
            if bad:
                violations.append(f"{rel}: {sorted(bad)}")
        self.assertEqual(violations, [])

    def test_workflows_avoid_io_and_db_imports(self) -> None:
        violations: list[str] = []
        for py_file in sorted((PACKAGE_ROOT / "workflows").rglob("*.py")):
            bad = _imported_root_modules(py_file) & WORKFLOW_FORBIDDEN_MODULES
            if bad:
                violations.append(f"{py_file.name}: {sorted(bad)}")
        self.assertEqual(violations, [])

    def test_contracts_use_stdlib_only(self) -> None:
        stdlib = sys.stdlib_module_names
        violations: list[str] = []
        for py_file in sorted((PACKAGE_ROOT / "contracts").rglob("*.py")):
            non_stdlib = _imported_root_modules(py_file) - stdlib
            if non_stdlib:
                violations.append(f"{py_file.name}: {sorted(non_stdlib)}")
        self.assertEqual(violations, [])


if __name__ == "__main__":
    unittest.main()
