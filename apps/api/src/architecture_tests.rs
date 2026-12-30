#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    const FEATURES: &[&str] = &[
        "datasets",
        "dbt",
        "environments",
        "lake",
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
                ![
                    "bin",
                    "mcp",
                    "routes",
                    "sql_engine",
                    "storage",
                    "temporal",
                    "workflows",
                ]
                .contains(&name.as_str())
            })
            .collect();
        directories.sort();
        assert_eq!(directories, FEATURES);
    }

    // Scan code rather than comments or example strings in the test module itself.
    fn rust_tokens(source: &str) -> Vec<String> {
        let bytes = source.as_bytes();
        let mut tokens = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i..].starts_with(b"//") {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            } else if bytes[i..].starts_with(b"/*") {
                i += 2;
                let mut depth = 1;
                while i < bytes.len() && depth > 0 {
                    if bytes[i..].starts_with(b"/*") {
                        depth += 1;
                        i += 2;
                    } else if bytes[i..].starts_with(b"*/") {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            } else if bytes[i] == b'r' && {
                let mut end = i + 1;
                while end < bytes.len() && bytes[end] == b'#' {
                    end += 1;
                }
                end < bytes.len() && bytes[end] == b'"'
            } {
                let mut opening = i + 1;
                while bytes[opening] == b'#' {
                    opening += 1;
                }
                let suffix = format!("\"{}", "#".repeat(opening - i - 1));
                i = source[opening + 1..]
                    .find(&suffix)
                    .map(|end| opening + 1 + end + suffix.len())
                    .unwrap_or(bytes.len());
            } else if bytes[i] == b'"' {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                    } else if bytes[i] == b'"' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
            } else if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                tokens.push(source[start..i].to_string());
            } else if bytes[i..].starts_with(b"::") {
                tokens.push("::".into());
                i += 2;
            } else {
                if b"{}*,;".contains(&bytes[i]) {
                    tokens.push((bytes[i] as char).to_string());
                }
                i += 1;
            }
        }
        tokens
    }

    fn import_paths(tokens: &[String]) -> Vec<Vec<String>> {
        fn tree(
            tokens: &[String],
            index: &mut usize,
            prefix: &[String],
            paths: &mut Vec<Vec<String>>,
        ) {
            while *index < tokens.len() && !["}", ";"].contains(&tokens[*index].as_str()) {
                let mut path = prefix.to_vec();
                while *index < tokens.len()
                    && !["{", "}", ",", ";", "as"].contains(&tokens[*index].as_str())
                {
                    if tokens[*index] != "::" {
                        path.push(tokens[*index].clone());
                    }
                    *index += 1;
                }
                if *index < tokens.len() && tokens[*index] == "{" {
                    *index += 1;
                    tree(tokens, index, &path, paths);
                    *index += 1;
                } else {
                    paths.push(path);
                }
                if *index < tokens.len() && tokens[*index] == "as" {
                    *index += 2;
                }
                if *index < tokens.len() && tokens[*index] == "," {
                    *index += 1;
                } else {
                    break;
                }
            }
        }
        let mut paths = Vec::new();
        for (index, token) in tokens.iter().enumerate() {
            if token == "use" {
                tree(tokens, &mut (index + 1), &[], &mut paths);
            }
        }
        paths
    }

    fn has_stale_namespace(source: &str) -> bool {
        let tokens = rust_tokens(source);
        tokens.windows(2).any(|pair| {
            pair[0] == "shared" && pair[1] == "::" || pair[0] == "mod" && pair[1] == "shared"
        }) || import_paths(&tokens)
            .iter()
            .any(|path| path.iter().any(|part| part == "shared"))
    }

    fn imports_root_adapter(source: &str) -> bool {
        let tokens = rust_tokens(source);
        tokens.windows(3).any(|parts| {
            ["crate", "portia_api"].contains(&parts[0].as_str())
                && parts[1] == "::"
                && ["storage", "sql_engine"].contains(&parts[2].as_str())
        }) || import_paths(&tokens).iter().any(|path| {
            path.len() >= 2
                && ["crate", "portia_api"].contains(&path[0].as_str())
                && ["storage", "sql_engine"].contains(&path[1].as_str())
        })
    }

    #[test]
    fn reusable_modules_live_directly_under_src() {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        assert!(!src.join("shared").exists());
        let lib = fs::read_to_string(src.join("lib.rs")).unwrap();
        for module in ["error", "job_status", "observability", "schema", "workload"] {
            assert!(src.join(format!("{module}.rs")).is_file());
            assert!(lib.contains(&format!("pub mod {module};")));
        }
        for module in ["sql_engine", "storage", "temporal"] {
            assert!(src.join(module).join("mod.rs").is_file());
            assert!(lib.contains(&format!("pub mod {module};")));
        }
        for file in collect_rs_files(&src) {
            assert!(
                !has_stale_namespace(&fs::read_to_string(&file).unwrap()),
                "stale namespace: {}",
                file.display()
            );
        }
    }

    #[test]
    fn import_checks_cover_groups_aliases_and_ignore_examples() {
        for source in [
            "use crate::{shared as legacy};",
            "pub mod shared;",
            "use portia_api::{shared::{schema::RelationSchema}};",
            "let value: crate::shared::schema::RelationSchema;",
        ] {
            assert!(has_stale_namespace(source), "{source}");
        }
        assert!(!has_stale_namespace(
            "// pub mod shared;\nlet example = r#\"use crate::shared::schema;\"#;"
        ));
        for source in [
            "use crate::storage::ObjectStore;",
            "use crate::{schema::RelationSchema, storage::{ObjectStore}};",
            "use portia_api::{sql_engine as engine};",
        ] {
            assert!(imports_root_adapter(source), "{source}");
        }
        assert!(!imports_root_adapter(
            "use crate::{raw_assets::{storage::RawStorageManager}, schema::RelationSchema};"
        ));
    }

    #[test]
    fn dataset_materialization_owns_environment_propagation() {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        assert!(!src.join("lake_refresh").exists());
        let materialization = src.join("datasets/materialization");
        assert!(materialization.join("mod.rs").is_file());
        assert!(fs::read_to_string(src.join("datasets/mod.rs"))
            .unwrap()
            .contains("pub mod materialization;"));
        let files = collect_rs_files(&materialization.join("repository"));
        assert!(!files.is_empty());
        assert_no_violations(
            &files
                .iter()
                .filter(|path| {
                    !path
                        .file_stem()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .starts_with("pg_")
                })
                .cloned()
                .collect::<Vec<_>>(),
            &["sqlx::", "Postgres"],
            "materialization contracts",
        );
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
            &["crate::jobs", "portia_api::jobs"],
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
            for file in &files {
                assert!(
                    !imports_root_adapter(&fs::read_to_string(file).unwrap()),
                    "adapter import: {}",
                    file.display()
                );
            }
            assert_no_violations(
                &files,
                &["sqlx::", "super::*", "Postgres"],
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

    #[test]
    fn delivery_layer_has_no_direct_workflow_starts() {
        let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = collect_rs_files(&src_dir.join("routes"));
        files.extend(collect_rs_files(&src_dir.join("mcp")));
        assert!(!files.is_empty(), "delivery route/mcp files must exist");

        assert_no_violations(
            &files,
            &[
                ".start_kaggle_import",
                ".start_google_drive_import",
                ".start_lake_ingestion",
                ".start_dataset_reconciliation",
                ".start_query_execution",
                ".start_dbt_materialization",
                ".start_workspace_lake_refresh",
                "TemporalClient::start_",
                "with_launcher(",
            ],
            "delivery direct workflow start",
        );
    }

    #[test]
    fn all_eight_job_repositories_enqueue_atomically() {
        let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let repo_files = [
            "query_execution/repository/pg_execution.rs",
            "raw_assets/repository/pg_job.rs",
            "raw_assets/repository/pg_google_drive_job.rs",
            "raw_assets/repository/pg_url_job.rs",
            "lake/repository/pg_job.rs",
            "datasets/repository/pg_job.rs",
            "datasets/materialization/repository/pg_refresh.rs",
            "dbt/repository/pg_materialization.rs",
        ];
        for rel_path in repo_files {
            let full_path = src_dir.join(rel_path);
            let content = fs::read_to_string(&full_path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", full_path.display()));
            assert!(
                content.contains("PostgresWorkflowDispatchOutboxRepository::enqueue_conn"),
                "{rel_path} must enqueue via PostgresWorkflowDispatchOutboxRepository::enqueue_conn"
            );
        }
    }
}
