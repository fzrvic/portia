#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    const FEATURES: &[&str] = &[
        "datasets",
        "dbt",
        "environments",
        "lake",
        "lake_refresh",
        "query_execution",
        "raw_assets",
        "workspaces",
    ];

    fn collect_feature_files(src: &Path) -> Vec<PathBuf> {
        FEATURES
            .iter()
            .flat_map(|name| collect_rs_files(&src.join(name)))
            .collect()
    }

    #[test]
    fn feature_packages_live_directly_under_src() {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        assert!(!src.join("modules").exists());
        let lib = fs::read_to_string(src.join("lib.rs")).unwrap();
        for feature in FEATURES {
            assert!(src.join(feature).join("mod.rs").is_file());
            assert!(lib.contains(&format!("pub mod {feature};")));
        }
        let mut directories: Vec<_> = fs::read_dir(&src)
            .unwrap()
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| {
                !["bin", "mcp", "routes", "shared", "workflows"].contains(&name.as_str())
            })
            .collect();
        directories.sort();
        assert_eq!(directories, FEATURES);
    }

    fn collect_rs_files(dir: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        if dir.is_dir() {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    files.extend(collect_rs_files(&path));
                } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
                    files.push(path);
                }
            }
        }
        files
    }

    fn check_file_forbidden_tokens(
        path: &Path,
        forbidden_tokens: &[&str],
    ) -> Vec<(usize, String, String)> {
        let content = fs::read_to_string(path).unwrap();
        let mut violations = Vec::new();
        let mut in_test_module = false;

        for (line_idx, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("#[cfg(test)]") {
                in_test_module = true;
            }
            if in_test_module {
                continue;
            }
            if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
                continue;
            }
            for &token in forbidden_tokens {
                if trimmed.contains(token) {
                    violations.push((line_idx + 1, token.to_string(), line.to_string()));
                }
            }
        }
        violations
    }

    fn assert_no_violations(files: &[PathBuf], forbidden: &[&str], label: &str) {
        let mut all_violations = Vec::new();
        for file in files {
            for (line_num, token, line_content) in check_file_forbidden_tokens(file, forbidden) {
                all_violations.push(format!(
                    "{}:{}: forbidden token '{}' in {} -> '{}'",
                    file.display(),
                    line_num,
                    token,
                    label,
                    line_content.trim()
                ));
            }
        }
        assert!(
            all_violations.is_empty(),
            "{label} architecture violations detected:\n{}",
            all_violations.join("\n")
        );
    }

    #[test]
    fn jobs_are_feature_owned() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        assert!(!root.join("jobs").exists());
        assert_no_violations(
            &collect_feature_files(&root),
            &["crate::jobs", "learnsql_api::jobs"],
            "feature ownership",
        );
    }

    #[test]
    fn repositories_only_own_record_persistence() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let files: Vec<_> = collect_feature_files(&root)
            .into_iter()
            .filter(|p| {
                p.file_name().unwrap() == "repository.rs"
                    || p.components().any(|c| c.as_os_str() == "repository")
            })
            .collect();
        for file in &files {
            assert!(![
                "workflow",
                "executor",
                "importer",
                "catalog",
                "duckdb_catalog",
                "storage",
                "store",
                "runner",
                "local_object_storage"
            ]
            .contains(&file.file_stem().unwrap().to_str().unwrap()));
        }
        assert_no_violations(
            &files,
            &[
                "pub trait DatasetWorkflowLauncher",
                "pub trait LakeWorkflowLauncher",
                "pub trait QueryWorkflowLauncher",
                "pub trait QueryEngineExecutor",
                "pub trait RawStorageManager",
                "pub trait LakeCatalogManager",
                "pub trait DbtProjectStore",
                "pub trait WorkspaceStorageCleaner",
                "pub trait EnvironmentSchemaInspector",
                "pub trait EnvironmentDatabaseProvisioner",
            ],
            "record persistence",
        );
    }

    #[test]
    fn split_repository_contracts_are_independent() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        for feature in ["lake", "raw_assets", "datasets", "query_execution"] {
            let dir = root.join(feature).join("repository");
            assert!(dir.join("mod.rs").exists());
            assert!(!dir.with_extension("rs").exists());
            let files: Vec<_> = collect_rs_files(&dir)
                .into_iter()
                .filter(|p| {
                    let name = p.file_stem().unwrap().to_str().unwrap();
                    name != "mod"
                        && !["pg_", "duckdb_", "local_"]
                            .iter()
                            .any(|prefix| name.starts_with(prefix))
                })
                .collect();
            assert!(!files.is_empty());
            assert_no_violations(
                &files,
                &[
                    "sqlx::",
                    "super::*",
                    "shared::storage",
                    "shared::sql_engine",
                    "Postgres",
                ],
                "repository contracts",
            );
        }
    }

    #[test]
    fn modules_do_not_own_delivery() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let files = collect_feature_files(&dir);
        for file in &files {
            assert!(!file.components().any(|c| matches!(
                c.as_os_str().to_str(),
                Some("routes" | "mcp" | "routes.rs" | "mcp.rs")
            )));
        }
        assert_no_violations(
            &files,
            &["crate::routes", "crate::mcp", "axum::", "rmcp::"],
            "feature modules",
        );
    }

    #[test]
    fn legacy_ddd_directories_do_not_exist() {
        let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        for legacy in ["domain", "application", "infrastructure"] {
            assert!(
                !src_dir.join(legacy).exists(),
                "legacy directory src/{legacy} must not exist"
            );
        }
    }

    #[test]
    fn module_models_have_no_delivery_or_database_query_dependencies() {
        let modules_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let files: Vec<PathBuf> = collect_feature_files(&modules_dir)
            .into_iter()
            .filter(|p| {
                p.file_name().and_then(|n| n.to_str()) == Some("model.rs")
                    || p.components().any(|c| c.as_os_str() == "model")
            })
            .collect();
        assert!(
            !files.is_empty(),
            "feature packages under src must contain model files"
        );

        assert_no_violations(
            &files,
            &[
                "sqlx::query",
                "sqlx::PgPool",
                "axum",
                "rmcp",
                "crate::routes",
                "crate::mcp",
                "temporalio_sdk",
            ],
            "module model",
        );
    }

    #[test]
    fn module_services_have_no_delivery_or_direct_sql_dependencies() {
        let modules_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let files: Vec<PathBuf> = collect_feature_files(&modules_dir)
            .into_iter()
            .filter(|p| p.file_name().and_then(|n| n.to_str()) == Some("service.rs"))
            .collect();
        assert!(
            !files.is_empty(),
            "feature packages under src must contain service.rs files"
        );

        assert_no_violations(
            &files,
            &[
                "sqlx::query",
                "sqlx::PgPool",
                "axum",
                "rmcp",
                "crate::routes",
                "crate::mcp",
            ],
            "module service",
        );
    }

    #[test]
    fn delivery_routes_and_mcp_have_no_direct_sql_queries() {
        let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = collect_rs_files(&src_dir.join("routes"));
        files.extend(collect_rs_files(&src_dir.join("mcp")));
        files.extend(collect_feature_files(&src_dir).into_iter().filter(|p| {
            matches!(
                p.file_name().and_then(|n| n.to_str()),
                Some("routes.rs" | "mcp.rs")
            )
        }));
        assert!(!files.is_empty(), "delivery route/mcp files must exist");

        assert_no_violations(&files, &["sqlx::query", "sqlx::PgPool"], "delivery layer");
    }

    #[test]
    fn workflow_activities_depend_only_on_module_services_and_task_context() {
        let activities_dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/workflows/activities");
        let files: Vec<PathBuf> = collect_rs_files(&activities_dir)
            .into_iter()
            .filter(|p| p.file_name().and_then(|n| n.to_str()) != Some("task_context.rs"))
            .collect();
        assert!(
            !files.is_empty(),
            "src/workflows/activities must contain rust files"
        );

        assert_no_violations(
            &files,
            &["sqlx::", "axum::", "rmcp::", "Arc<dyn", "Semaphore"],
            "workflow activities",
        );
    }
}
