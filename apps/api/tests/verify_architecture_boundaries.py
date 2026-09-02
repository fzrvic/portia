#!/usr/bin/env python3
"""Architecture boundary verifier for DDD layers.

Asserts that:
1. `src/domain/` does not import infrastructure, storage, temporal, routes, mcp, or framework crates (sqlx, axum, rmcp).
2. `src/application/ports/` does not import infrastructure, repositories, routes, mcp, sqlx, axum, or rmcp.

Run with: python3 apps/api/tests/verify_architecture_boundaries.py
"""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[3]
DOMAIN_DIR = ROOT / "apps/api/src/domain"
PORTS_DIR = ROOT / "apps/api/src/application/ports"


def find_violations(
    directory: Path, forbidden_tokens: list[str], excluded_names: set[str] | None = None
) -> list[str]:
    violations = []
    for rs_file in sorted(directory.rglob("*.rs")):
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
                    violations.append(f"{rs_file.relative_to(ROOT)}:{idx}: forbidden token '{token}' in '{stripped}'")
    return violations


class ArchitectureBoundaryTests(unittest.TestCase):
    def test_domain_layer_inward_dependencies(self):
        forbidden = [
            "sqlx",
            "axum",
            "rmcp",
            "crate::infrastructure",
            "crate::repositories",
            "crate::routes",
            "crate::mcp",
            "crate::storage",
            "temporal_sdk",
        ]
        violations = find_violations(DOMAIN_DIR, forbidden)
        self.assertEqual(violations, [], f"Domain layer violations found:\n" + "\n".join(violations))

    def test_application_ports_layer_inward_dependencies(self):
        forbidden = [
            "sqlx",
            "axum",
            "rmcp",
            "crate::infrastructure",
            "crate::repositories",
            "crate::routes",
            "crate::mcp",
        ]
        violations = find_violations(PORTS_DIR, forbidden)
        self.assertEqual(violations, [], f"Application ports violations found:\n" + "\n".join(violations))

    def test_application_services_inward_dependencies(self):
        app_dir = ROOT / "apps/api/src/application"
        forbidden = [
            "sqlx",
            "axum",
            "rmcp",
            "crate::infrastructure::storage",
            "crate::infrastructure::postgres",
        ]
        violations = find_violations(app_dir, forbidden)
        self.assertEqual(violations, [], f"Application service violations found:\n" + "\n".join(violations))

    def test_workflow_activities_inward_dependencies(self):
        activities_dir = ROOT / "apps/api/src/workflows/activities"
        forbidden = [
            "crate::infrastructure",
            "infrastructure::",
            "application::ports::",
            "Arc<dyn",
            "Semaphore",
        ]
        violations = find_violations(activities_dir, forbidden, {"task_context.rs"})
        self.assertEqual(violations, [], f"Workflow activities violations found:\n" + "\n".join(violations))



    def test_delivery_routes_inward_dependencies(self):
        routes_dir = ROOT / "apps/api/src/routes"
        forbidden = [
            "crate::infrastructure::postgres",
        ]
        violations = find_violations(routes_dir, forbidden)
        self.assertEqual(violations, [], f"Routes layer violations found:\n" + "\n".join(violations))

    def test_individual_route_modules_have_zero_infrastructure_imports(self):
        routes_dir = ROOT / "apps/api/src/routes"
        forbidden = [
            "crate::infrastructure",
            "infrastructure::",
        ]
        route_files = [f for f in routes_dir.glob("*.rs") if f.name != "mod.rs"]
        violations = []
        for file in route_files:
            lines = file.read_text().splitlines()
            in_test_module = False
            for idx, line in enumerate(lines, start=1):
                stripped = line.strip()
                if stripped.startswith("#[cfg(test)]"):
                    in_test_module = True
                if in_test_module:
                    continue
                if stripped.startswith("//") or stripped.startswith("/*") or stripped.startswith("*"):
                    continue
                for token in forbidden:
                    if token in stripped:
                        violations.append(f"{file.relative_to(ROOT)}:{idx}: forbidden token '{token}' in '{stripped}'")
        self.assertEqual(violations, [], f"Individual route modules infrastructure violations found:\n" + "\n".join(violations))

    def test_mcp_layer_has_zero_infrastructure_imports(self):
        mcp_dir = ROOT / "apps/api/src/mcp"
        forbidden = [
            "crate::infrastructure",
            "infrastructure::",
        ]
        violations = find_violations(mcp_dir, forbidden)
        self.assertEqual(violations, [], f"MCP layer infrastructure violations found:\n" + "\n".join(violations))

    def test_legacy_repositories_storage_and_models_files_are_deleted(self):
        legacy_repositories_dir = ROOT / "apps/api/src/repositories"
        legacy_storage_file = ROOT / "apps/api/src/storage.rs"
        legacy_models_file = ROOT / "apps/api/src/models.rs"
        self.assertFalse(legacy_repositories_dir.exists(), "src/repositories/ must be permanently deleted")


        self.assertFalse(legacy_storage_file.exists(), "src/storage.rs must be permanently deleted")
        self.assertFalse(legacy_models_file.exists(), "src/models.rs must be permanently deleted")



if __name__ == "__main__":
    unittest.main()

