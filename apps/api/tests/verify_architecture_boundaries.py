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
import unittest

ROOT = Path(__file__).resolve().parents[3]
SRC_DIR = ROOT / "apps/api/src"
FEATURES = (
    "datasets", "dbt", "environments", "lake", "lake_refresh", "query_execution",
    "raw_assets", "workspaces",
)
FEATURE_DIRS = tuple(SRC_DIR / name for name in FEATURES)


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
        lib = (SRC_DIR / "lib.rs").read_text()
        for name in FEATURES:
            self.assertTrue((SRC_DIR / name / "mod.rs").is_file())
            self.assertIn(f"pub mod {name};", lib)
        hosts = {"bin", "mcp", "routes", "shared", "workflows"}
        self.assertEqual(
            {p.name for p in SRC_DIR.iterdir() if p.is_dir()} - hosts,
            set(FEATURES),
        )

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
            violations = find_violations(contracts, ["sqlx::", "super::*", "shared::storage", "shared::sql_engine", "Postgres"])
            self.assertEqual(violations, [], "\n".join(violations))

    def test_repositories_only_own_record_persistence(self):
        files = [p for folder in FEATURE_DIRS for p in ([folder / "repository.rs"] if (folder / "repository.rs").is_file() else []) + list((folder / "repository").glob("*.rs"))]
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
