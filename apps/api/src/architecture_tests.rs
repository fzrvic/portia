#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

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
            // Check use statements or direct references outside comments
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

    #[test]
    fn domain_layer_has_no_infrastructure_or_delivery_dependencies() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let domain_dir = manifest_dir.join("src/domain");
        assert!(domain_dir.exists(), "src/domain directory must exist");

        let files = collect_rs_files(&domain_dir);
        assert!(!files.is_empty(), "src/domain must contain rust files");

        let forbidden = [
            "sqlx",
            "axum",
            "rmcp",
            "crate::infrastructure",
            "crate::repositories",
            "crate::routes",
            "crate::mcp",
            "crate::storage",
            "temporal_sdk",
        ];

        let mut all_violations = Vec::new();
        for file in files {
            let violations = check_file_forbidden_tokens(&file, &forbidden);
            for (line_num, token, line_content) in violations {
                all_violations.push(format!(
                    "{}:{}: forbidden import/token '{}' in domain layer -> '{}'",
                    file.display(),
                    line_num,
                    token,
                    line_content.trim()
                ));
            }
        }

        assert!(
            all_violations.is_empty(),
            "Domain layer architecture violations detected:\n{}",
            all_violations.join("\n")
        );
    }

    #[test]
    fn application_ports_have_no_infrastructure_or_framework_dependencies() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let ports_dir = manifest_dir.join("src/application/ports");
        assert!(
            ports_dir.exists(),
            "src/application/ports directory must exist"
        );

        let files = collect_rs_files(&ports_dir);
        assert!(
            !files.is_empty(),
            "src/application/ports must contain rust files"
        );

        let forbidden = [
            "sqlx",
            "axum",
            "rmcp",
            "crate::infrastructure",
            "crate::repositories",
            "crate::routes",
            "crate::mcp",
        ];

        let mut all_violations = Vec::new();
        for file in files {
            let violations = check_file_forbidden_tokens(&file, &forbidden);
            for (line_num, token, line_content) in violations {
                all_violations.push(format!(
                    "{}:{}: forbidden import/token '{}' in application ports layer -> '{}'",
                    file.display(),
                    line_num,
                    token,
                    line_content.trim()
                ));
            }
        }

        assert!(
            all_violations.is_empty(),
            "Application ports architecture violations detected:\n{}",
            all_violations.join("\n")
        );
    }

    #[test]
    fn application_services_have_no_direct_infrastructure_or_framework_dependencies() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let app_dir = manifest_dir.join("src/application");
        assert!(app_dir.exists(), "src/application directory must exist");

        let files = collect_rs_files(&app_dir);
        assert!(!files.is_empty(), "src/application must contain rust files");

        let forbidden = [
            "sqlx",
            "axum",
            "rmcp",
            "crate::infrastructure::storage",
            "crate::infrastructure::postgres",
        ];

        let mut all_violations = Vec::new();
        for file in files {
            let violations = check_file_forbidden_tokens(&file, &forbidden);
            for (line_num, token, line_content) in violations {
                all_violations.push(format!(
                    "{}:{}: forbidden import/token '{}' in application service layer -> '{}'",
                    file.display(),
                    line_num,
                    token,
                    line_content.trim()
                ));
            }
        }

        assert!(
            all_violations.is_empty(),
            "Application service architecture violations detected:\n{}",
            all_violations.join("\n")
        );
    }

    #[test]
    fn activity_modules_depend_only_on_application_services_or_task_context() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let activities_dir = manifest_dir.join("src/workflows/activities");
        assert!(
            activities_dir.exists(),
            "src/workflows/activities directory must exist"
        );

        let files = collect_rs_files(&activities_dir);
        assert!(
            !files.is_empty(),
            "src/workflows/activities must contain rust files"
        );

        let forbidden = [
            "crate::infrastructure",
            "infrastructure::",
            "application::ports::",
            "Arc<dyn",
            "Semaphore",
        ];

        let mut all_violations = Vec::new();
        for file in files {
            if file
                .file_name()
                .is_some_and(|name| name == "task_context.rs")
            {
                continue;
            }
            let violations = check_file_forbidden_tokens(&file, &forbidden);
            for (line_num, token, line_content) in violations {
                all_violations.push(format!(
                    "{}:{}: forbidden import/token '{}' in workflow activities -> '{}'",
                    file.display(),
                    line_num,
                    token,
                    line_content.trim()
                ));
            }
        }

        assert!(
            all_violations.is_empty(),
            "Workflow activities architecture violations detected:\n{}",
            all_violations.join("\n")
        );
    }

    #[test]
    fn delivery_routes_do_not_import_concrete_postgres_repositories() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let routes_dir = manifest_dir.join("src/routes");
        assert!(routes_dir.exists(), "src/routes directory must exist");

        let files = collect_rs_files(&routes_dir);
        assert!(!files.is_empty(), "src/routes must contain rust files");

        let forbidden = ["crate::infrastructure::postgres"];

        let mut all_violations = Vec::new();
        for file in files {
            let violations = check_file_forbidden_tokens(&file, &forbidden);
            for (line_num, token, line_content) in violations {
                all_violations.push(format!(
                    "{}:{}: forbidden import/token '{}' in routes layer -> '{}'",
                    file.display(),
                    line_num,
                    token,
                    line_content.trim()
                ));
            }
        }

        assert!(
            all_violations.is_empty(),
            "Routes layer architecture violations detected:\n{}",
            all_violations.join("\n")
        );
    }

    #[test]
    fn individual_route_modules_do_not_import_infrastructure() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let routes_dir = manifest_dir.join("src/routes");
        assert!(routes_dir.exists(), "src/routes directory must exist");

        let files = collect_rs_files(&routes_dir);
        assert!(!files.is_empty(), "src/routes must contain rust files");

        let forbidden = ["crate::infrastructure", "infrastructure::"];

        let mut all_violations = Vec::new();
        for file in files {
            // mod.rs manages top-level router mounting (observability, body limit)
            if file.file_name().and_then(|s| s.to_str()) == Some("mod.rs") {
                continue;
            }
            let violations = check_file_forbidden_tokens(&file, &forbidden);
            for (line_num, token, line_content) in violations {
                all_violations.push(format!(
                    "{}:{}: forbidden import/token '{}' in route handler '{}' -> '{}'",
                    file.display(),
                    line_num,
                    token,
                    file.file_name().unwrap().to_str().unwrap(),
                    line_content.trim()
                ));
            }
        }

        assert!(
            all_violations.is_empty(),
            "Individual route module infrastructure violations detected:\n{}",
            all_violations.join("\n")
        );
    }

    #[test]
    fn mcp_modules_do_not_import_infrastructure() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mcp_dir = manifest_dir.join("src/mcp");
        assert!(mcp_dir.exists(), "src/mcp directory must exist");

        let files = collect_rs_files(&mcp_dir);
        assert!(!files.is_empty(), "src/mcp must contain rust files");

        let forbidden = ["crate::infrastructure", "infrastructure::"];

        let mut all_violations = Vec::new();
        for file in files {
            let violations = check_file_forbidden_tokens(&file, &forbidden);
            for (line_num, token, line_content) in violations {
                all_violations.push(format!(
                    "{}:{}: forbidden import/token '{}' in MCP module '{}' -> '{}'",
                    file.display(),
                    line_num,
                    token,
                    file.file_name().unwrap().to_str().unwrap(),
                    line_content.trim()
                ));
            }
        }

        assert!(
            all_violations.is_empty(),
            "MCP layer infrastructure violations detected:\n{}",
            all_violations.join("\n")
        );
    }

    #[test]
    fn activity_modules_do_not_import_infrastructure() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let activities_dir = manifest_dir.join("src/workflows/activities");
        assert!(
            activities_dir.exists(),
            "src/workflows/activities directory must exist"
        );

        let files = collect_rs_files(&activities_dir);
        assert!(
            !files.is_empty(),
            "src/workflows/activities must contain rust files"
        );

        let forbidden = ["crate::infrastructure", "infrastructure::"];

        let mut all_violations = Vec::new();
        for file in files {
            let violations = check_file_forbidden_tokens(&file, &forbidden);
            for (line_num, token, line_content) in violations {
                all_violations.push(format!(
                    "{}:{}: forbidden import/token '{}' in activity module '{}' -> '{}'",
                    file.display(),
                    line_num,
                    token,
                    file.file_name().unwrap().to_str().unwrap(),
                    line_content.trim()
                ));
            }
        }

        assert!(
            all_violations.is_empty(),
            "Activity modules infrastructure violations detected:\n{}",
            all_violations.join("\n")
        );
    }
}
