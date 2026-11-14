"""Regression tests for source-layout and Rust import boundary checks."""
from pathlib import Path
import tempfile
import unittest

from verify_architecture_boundaries import (
    FEATURES, HOST_DIRS, UTILITY_DIRS, UTILITY_FILES,
    has_stale_namespace, imports_root_adapter, root_layout_errors,
)


class ImportBoundaryTests(unittest.TestCase):
    def test_detects_stale_namespaces_in_qualified_grouped_and_aliased_imports(self):
        for source in (
            "pub mod shared;", "use crate::shared::schema::RelationSchema;",
            "use learnsql_api::{shared::{schema::RelationSchema}};",
            "use crate::{shared as legacy};", "use shared::temporal::*;",
            "let value: crate::shared::schema::RelationSchema;",
        ):
            with self.subTest(source=source):
                self.assertTrue(has_stale_namespace(source))

    def test_ignores_comments_literals_and_unrelated_names(self):
        for source in (
            '// use crate::shared::schema;\nuse crate::schema;',
            '/* pub mod shared; */ use crate::temporal;',
            'let value = "use crate::shared::schema;";',
            'let value = r#"pub mod shared;"#;',
            'use crate::schema::RelationSchema; let shared_value = 1;',
        ):
            with self.subTest(source=source):
                self.assertFalse(has_stale_namespace(source))

    def test_detects_root_adapters_in_grouped_aliased_and_multiline_imports(self):
        for source in (
            "use crate::storage::ObjectStore;", "use learnsql_api::sql_engine::*;",
            "type Adapter = crate::storage::S3ObjectStore;",
            "use crate::{schema::RelationSchema, storage::{self, ObjectStore}};",
            "use crate::{sql_engine as engine};",
            "pub use crate::{\n storage::ObjectStore,\n};",
        ):
            with self.subTest(source=source):
                self.assertTrue(imports_root_adapter(source))

    def test_allows_feature_contracts_and_schema_types(self):
        for source in (
            "use crate::raw_assets::storage::RawStorageManager;",
            "use crate::{raw_assets::{storage::RawStorageManager}, schema::RelationSchema};",
            '// use crate::storage::ObjectStore;\nuse crate::schema::RelationSchema;',
            'let example = "use crate::sql_engine::*;";',
        ):
            with self.subTest(source=source):
                self.assertFalse(imports_root_adapter(source))


class RootLayoutTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.src = Path(self.temp.name)
        for name in (*FEATURES, *UTILITY_DIRS):
            (self.src / name).mkdir()
            (self.src / name / "mod.rs").touch()
        for name in UTILITY_FILES:
            (self.src / f"{name}.rs").touch()
        for name in HOST_DIRS:
            (self.src / name).mkdir()
        (self.src / "lib.rs").write_text("\n".join(
            f"pub mod {name};" for name in (*FEATURES, *UTILITY_DIRS, *UTILITY_FILES)
        ))

    def test_accepts_root_features_and_infrastructure(self):
        self.assertEqual(root_layout_errors(self.src), [])

    def test_rejects_missing_module_and_missing_declaration(self):
        (self.src / "schema.rs").unlink()
        self.assertIn("missing root module: schema", root_layout_errors(self.src))
        (self.src / "lib.rs").write_text("")
        self.assertIn("missing root module: temporal", root_layout_errors(self.src))

    def test_rejects_unexpected_directory_and_legacy_namespace(self):
        (self.src / "shared").mkdir()
        self.assertIn("shared namespace must be removed", root_layout_errors(self.src))
        self.assertIn("unexpected or missing root directories", root_layout_errors(self.src))
        (self.src / "shared").rmdir()
        (self.src / "unexpected").mkdir()
        self.assertIn("unexpected or missing root directories", root_layout_errors(self.src))


if __name__ == "__main__":
    unittest.main()
