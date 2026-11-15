#!/usr/bin/env python3
"""Architecture boundary verifier for modular `apps/api` layout.

Asserts that:
1. Legacy DDD directories (`src/domain`, `src/application`, `src/infrastructure`) do not exist.
2. Module models (`src/<feature>/model*`) have no delivery or `sqlx::query`/`PgPool` dependencies.
3. Module services (`src/<feature>/service.rs`) have no delivery or direct SQL dependencies.
4. Delivery handlers (`src/routes/`, `src/mcp/`, `src/<feature>/{routes,mcp}.rs`) have no direct `sqlx::query` calls.
5. Workflow activities (`src/workflows/activities/`) do not import `sqlx::`, `axum::`, `rmcp::`, `Arc<dyn`, or `Semaphore`.

Run with: python3 apps/api/tests/verify_architecture_boundaries.py
"""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[3]
SRC_DIR = ROOT / "apps/api/src"
FEATURES = (
    "datasets", "dbt", "environments", "lake", "query_execution",
    "raw_assets", "workspaces",
)
FEATURE_DIRS = tuple(SRC_DIR / name for name in FEATURES)


UTILITY_FILES = ("error", "job_status", "observability", "schema", "workload")
UTILITY_DIRS = ("sql_engine", "storage", "temporal")
HOST_DIRS = {"bin", "mcp", "routes", "workflows"}


def root_layout_errors(src: Path) -> list[str]:
    errors = []
    if (src / "shared").exists():
        errors.append("shared namespace must be removed")
    lib = (src / "lib.rs").read_text()
    for name in (*FEATURES, *UTILITY_DIRS, *UTILITY_FILES):
        path = src / name / "mod.rs" if name in (*FEATURES, *UTILITY_DIRS) else src / f"{name}.rs"
        if not path.is_file() or f"pub mod {name};" not in lib:
            errors.append(f"missing root module: {name}")
    directories = {p.name for p in src.iterdir() if p.is_dir()}
    if directories != set(FEATURES) | set(UTILITY_DIRS) | HOST_DIRS:
        errors.append("unexpected or missing root directories")
    return errors


def rust_tokens(source: str) -> list[str]:
    """Read identifiers and import punctuation, excluding comments and literals."""
    pattern = r'//[^\n]*|/\*.*?\*/|r(?P<hashes>\#*)".*?"(?P=hashes)|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])\'|::|[A-Za-z_]\w*|[{}*,;]'
    return [
        m.group() for m in re.finditer(pattern, source, re.DOTALL)
        if not m.group().startswith(('//', '/*', '"', "'"))
        and not re.match(r'r\#*"', m.group())
    ]


def import_paths(tokens: list[str]) -> list[list[str]]:
    """Expand Rust use trees, including nested groups and aliases."""
    paths = []

    def tree(index: int, prefix: list[str]) -> int:
        while index < len(tokens) and tokens[index] not in ("}", ";"):
            path = prefix.copy()
            while index < len(tokens) and tokens[index] not in ("{", "}", ",", ";", "as"):
                if tokens[index] != "::":
                    path.append(tokens[index])
                index += 1
            if index < len(tokens) and tokens[index] == "{":
                index = tree(index + 1, path) + 1
            else:
                paths.append(path)
            if index < len(tokens) and tokens[index] == "as":
                index += 2
            if index < len(tokens) and tokens[index] == ",":
                index += 1
            else:
                break
        return index

    for index, token in enumerate(tokens):
        if token == "use":
            tree(index + 1, [])
    return paths


def has_stale_namespace(source: str) -> bool:
    tokens = rust_tokens(source)
    return (
        any(a == "shared" and b == "::" or a == "mod" and b == "shared"
            for a, b in zip(tokens, tokens[1:]))
        or any("shared" in path for path in import_paths(tokens))
    )


def imports_root_adapter(source: str) -> bool:
    tokens = rust_tokens(source)
    qualified = any(
        a in ("crate", "learnsql_api") and b == "::" and c in ("storage", "sql_engine")
        for a, b, c in zip(tokens, tokens[1:], tokens[2:])
    )
    return qualified or any(
        len(path) >= 2 and path[0] in ("crate", "learnsql_api")
        and path[1] in ("storage", "sql_engine")
        for path in import_paths(tokens)
    )


def feature_files(pattern: str = "*.rs") -> list[Path]:
    return [path for folder in FEATURE_DIRS for path in folder.rglob(pattern)]


def find_violations(
    files: list[Path], forbidden_tokens: list[str], excluded_names: set[str] | None = None
) -> list[str]:
    violations = []
    for rs_file in sorted(files):
        if rs_file.name in (excluded_names or set()):
            continue
        lines = rs_file.read_text().splitlines()
        in_test_module = False
        for idx, line in enumerate(lines, start=1):
            stripped = line.strip()
            if stripped.startswith("#[cfg(test)]"):
                in_test_module = True
            if in_test_module:
                continue
            if stripped.startswith("//") or stripped.startswith("/*") or stripped.startswith("*"):
                continue
            for token in forbidden_tokens:
                if token in stripped:
                    violations.append(
                        f"{rs_file.relative_to(ROOT)}:{idx}: forbidden token '{token}' in '{stripped}'"
                    )
    return violations


class ArchitectureBoundaryTests(unittest.TestCase):
    def test_feature_packages_live_directly_under_src(self):
        self.assertFalse((SRC_DIR / "modules").exists())
        self.assertEqual(root_layout_errors(SRC_DIR), [])

    def test_no_stale_shared_namespace(self):
        stale = [str(p.relative_to(SRC_DIR)) for p in SRC_DIR.rglob("*.rs")
                 if has_stale_namespace(p.read_text())]
        self.assertEqual(stale, [])

    def test_dataset_materialization_owns_environment_propagation(self):
        self.assertFalse((SRC_DIR / "lake_refresh").exists())
        materialization = SRC_DIR / "datasets/materialization"
        self.assertTrue((materialization / "mod.rs").is_file())
        self.assertIn("pub mod materialization;", (SRC_DIR / "datasets/mod.rs").read_text())
        contracts = [p for p in (materialization / "repository").glob("*.rs")
                     if p.stem != "mod" and not p.stem.startswith("pg_")]
        self.assertTrue(contracts)
        self.assertEqual(find_violations(contracts, ["sqlx::", "Postgres"]), [])
        self.assertFalse(any(imports_root_adapter(p.read_text()) for p in contracts))

    def test_modules_do_not_own_delivery(self):
        for path in feature_files("*"):
            self.assertNotIn(path.name, {"routes.rs", "mcp.rs", "routes", "mcp"})
        violations = find_violations(feature_files(), ["crate::routes", "crate::mcp", "axum::", "rmcp::"])
        self.assertEqual(violations, [], "\n".join(violations))

    def test_split_repository_contracts(self):
        for feature in ("lake", "raw_assets", "datasets", "query_execution"):
            folder = SRC_DIR / feature / "repository"
            self.assertFalse(folder.with_suffix(".rs").exists())
            self.assertTrue((folder / "mod.rs").exists())
            contracts = [p for p in folder.glob("*.rs") if p.stem != "mod" and not p.stem.startswith(("pg_", "duckdb_", "local_"))]
            self.assertTrue(contracts)
            violations = find_violations(contracts, ["sqlx::", "super::*", "Postgres"])
            self.assertEqual(violations, [], "\n".join(violations))
            self.assertFalse(any(imports_root_adapter(p.read_text()) for p in contracts))

    def test_repositories_only_own_record_persistence(self):
        files = [p for p in feature_files() if p.name == "repository.rs" or "repository" in p.relative_to(SRC_DIR).parts]
        non_persistence = {"workflow", "executor", "importer", "catalog", "duckdb_catalog", "storage", "store", "runner", "local_object_storage"}
        for path in files:
            self.assertNotIn(path.stem, non_persistence)
        violations = find_violations(files, ["pub trait " + name for name in ("DatasetWorkflowLauncher", "LakeWorkflowLauncher", "QueryWorkflowLauncher", "QueryEngineExecutor", "KaggleImporter", "GoogleDriveImporter", "RawStorageManager", "LakeCatalogManager", "DbtProjectStore", "WorkspaceStorageCleaner", "EnvironmentSchemaInspector", "EnvironmentDatabaseProvisioner")])
        self.assertEqual(violations, [], "\n".join(violations))

    def test_jobs_have_feature_owners(self):
        self.assertFalse((SRC_DIR / "jobs").exists())
        violations = find_violations(feature_files(), ["crate::jobs", "learnsql_api::jobs", "sqlx::query"], excluded_names={p.name for p in feature_files() if "repository" in p.parts or p.name == "repository.rs" or p.name.startswith("pg_")})
        self.assertEqual(violations, [], "\n".join(violations))

    def test_legacy_ddd_directories_removed(self):
        for legacy in ("domain", "application", "infrastructure"):
            self.assertFalse(
                (SRC_DIR / legacy).exists(),
                f"Legacy directory apps/api/src/{legacy} must be removed",
            )

    def test_module_models_boundaries(self):
        files = [
            p
            for p in feature_files()
            if p.name == "model.rs" or "model" in p.relative_to(SRC_DIR).parts
        ]
        self.assertTrue(files, "Expected module model files under apps/api/src/<feature>")
        violations = find_violations(
            files,
            ["sqlx::query", "sqlx::PgPool", "axum", "rmcp", "crate::routes", "crate::mcp", "temporalio_sdk"],
        )
        self.assertEqual(violations, [], "\n".join(violations))

    def test_module_services_boundaries(self):
        files = feature_files("service.rs")
        self.assertTrue(files, "Expected module service.rs files under apps/api/src/<feature>")
        violations = find_violations(
            files,
            ["sqlx::query", "sqlx::PgPool", "axum", "rmcp", "crate::routes", "crate::mcp"],
        )
        self.assertEqual(violations, [], "\n".join(violations))

    def test_delivery_routes_and_mcp_no_direct_sql(self):
        files = (
            list((SRC_DIR / "routes").rglob("*.rs"))
            + list((SRC_DIR / "mcp").rglob("*.rs"))
            + feature_files("routes.rs")
            + feature_files("mcp.rs")
        )
        self.assertTrue(files, "Expected delivery route/mcp files")
        violations = find_violations(files, ["sqlx::query", "sqlx::PgPool"])
        self.assertEqual(violations, [], "\n".join(violations))

    def test_workflow_activities_boundaries(self):
        activities_dir = SRC_DIR / "workflows/activities"
        files = list(activities_dir.rglob("*.rs"))
        self.assertTrue(files, "Expected workflow activity files")
        violations = find_violations(
            files,
            ["sqlx::", "axum::", "rmcp::", "Arc<dyn", "Semaphore"],
            {"task_context.rs"},
        )
        self.assertEqual(violations, [], "\n".join(violations))


if __name__ == "__main__":
    unittest.main()
