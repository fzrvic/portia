use std::path::{Component, Path};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::execution_policy::validate_model_template;

/// DbtModel entity representing a transformed relational model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbtModel {
    pub id: Uuid,
    pub project_id: Uuid,
    pub revision_id: Option<Uuid>,
    pub name: String,
    pub path: String,
    pub lake_table_name: String,
    pub enabled: bool,
    pub test_definitions: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl DbtModel {
    pub fn new(
        id: Uuid,
        project_id: Uuid,
        revision_id: Option<Uuid>,
        name: impl Into<String>,
        path: impl Into<String>,
        lake_table_name: impl Into<String>,
        enabled: bool,
        test_definitions: serde_json::Value,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        let name = validate_identifier("Model name", name.into())?;
        let lake_table_name = validate_identifier("Lake table name", lake_table_name.into())?;
        let path = validate_model_path(path.into())?;
        let tests: Vec<DbtTestDefinition> = serde_json::from_value(test_definitions.clone())
            .map_err(|e| format!("Invalid test definitions: {e}"))?;
        validate_tests(tests)?;

        Ok(Self {
            id,
            project_id,
            revision_id,
            name,
            path,
            lake_table_name,
            enabled,
            test_definitions,
            created_at,
            updated_at,
        })
    }

    pub fn tests(&self) -> Vec<DbtTestDefinition> {
        serde_json::from_value(self.test_definitions.clone()).unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelDefinition {
    pub name: String,
    pub path: String,
    pub lake_table_name: String,
    pub sql: String,
    pub tests: Vec<DbtTestDefinition>,
}

/// A deliberately small, declarative subset of dbt's built-in generic tests.
/// The runner renders these into platform-owned YAML, never executes supplied YAML.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbtTestDefinition {
    #[serde(rename = "type")]
    pub kind: String,
    pub column: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<String>>,
}

/// Model mutation requested within a project draft revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DbtModelMutation {
    Create {
        name: String,
        path: String,
        lake_table_name: String,
        test_definitions: serde_json::Value,
    },
    Update {
        model_id: Uuid,
        name: String,
        path: String,
        lake_table_name: String,
        test_definitions: serde_json::Value,
    },
    Delete {
        model_id: Uuid,
    },
}

/// Result of applying a model mutation and publishing a revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DbtModelMutationResult {
    Created(DbtModel),
    Updated(Option<DbtModel>),
    Deleted(bool),
}

impl ModelDefinition {
    pub fn validate(
        name: impl Into<String>,
        path: impl Into<String>,
        lake_table_name: impl Into<String>,
        sql: impl Into<String>,
    ) -> Result<Self, String> {
        Self::validate_with_tests(name, path, lake_table_name, sql, Vec::new())
    }

    pub fn validate_with_tests(
        name: impl Into<String>,
        path: impl Into<String>,
        lake_table_name: impl Into<String>,
        sql: impl Into<String>,
        tests: Vec<DbtTestDefinition>,
    ) -> Result<Self, String> {
        let name = validate_identifier("Model name", name.into())?;
        let lake_table_name = validate_identifier("Lake table name", lake_table_name.into())?;
        let path = validate_model_path(path.into())?;
        let sql = sql.into();
        if sql.trim().is_empty() {
            return Err("Model SQL is required".to_string());
        }
        validate_model_template(&sql)?;
        let tests = validate_tests(tests)?;
        Ok(Self {
            name,
            path,
            lake_table_name,
            sql,
            tests,
        })
    }
}

fn validate_tests(tests: Vec<DbtTestDefinition>) -> Result<Vec<DbtTestDefinition>, String> {
    if tests.len() > 100 {
        return Err("A model may define at most 100 tests".to_string());
    }
    tests
        .into_iter()
        .map(|test| {
            let column = validate_identifier("Test column", test.column)?;
            match test.kind.as_str() {
                "not_null" | "unique" if test.values.is_none() => Ok(DbtTestDefinition {
                    kind: test.kind,
                    column,
                    values: None,
                }),
                "accepted_values" => {
                    let values = test.values.ok_or_else(|| {
                        "accepted_values tests require a non-empty values list".to_string()
                    })?;
                    if values.is_empty() || values.len() > 1_000 {
                        return Err(
                            "accepted_values requires between 1 and 1000 values".to_string()
                        );
                    }
                    let values = values
                        .into_iter()
                        .map(|value| {
                            let value = value.trim().to_string();
                            if value.is_empty() || value.len() > 255 {
                                Err(
                                    "accepted_values entries must be between 1 and 255 characters"
                                        .to_string(),
                                )
                            } else {
                                Ok(value)
                            }
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok(DbtTestDefinition {
                        kind: test.kind,
                        column,
                        values: Some(values),
                    })
                }
                "not_null" | "unique" => Err(format!("{} tests do not accept values", test.kind)),
                _ => Err("Test type must be one of: not_null, unique, accepted_values".to_string()),
            }
        })
        .collect()
}

fn validate_identifier(label: &str, value: String) -> Result<String, String> {
    let value = value.trim().to_string();
    if value.is_empty() || value.len() > 255 {
        return Err(format!("{label} must be between 1 and 255 characters"));
    }
    if !value
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return Err(format!(
            "{label} may contain only letters, numbers, and underscores"
        ));
    }
    Ok(value)
}

fn validate_model_path(value: String) -> Result<String, String> {
    let value = value.trim().replace('\\', "/");
    let path = Path::new(&value);
    if value.is_empty()
        || path.is_absolute()
        || !value.ends_with(".sql")
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err("Model path must be a relative .sql path without traversal".to_string());
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::{DbtTestDefinition, ModelDefinition};

    #[test]
    fn validates_a_workspace_model_definition() {
        let model = ModelDefinition::validate(
            "customer_orders",
            "models/marts/customer_orders.sql",
            "customer_orders",
            "select 1 as customer_id",
        )
        .unwrap();
        assert_eq!(model.path, "models/marts/customer_orders.sql");
    }

    #[test]
    fn rejects_empty_sql_and_unsafe_paths() {
        assert!(ModelDefinition::validate("orders", "models/orders.sql", "orders", " ").is_err());
        assert!(
            ModelDefinition::validate("orders", "../orders.sql", "orders", "select 1").is_err()
        );
        assert!(
            ModelDefinition::validate("orders", "/models/orders.sql", "orders", "select 1")
                .is_err()
        );
    }

    #[test]
    fn permits_approved_macros_but_rejects_hooks() {
        assert!(ModelDefinition::validate(
            "orders",
            "models/orders.sql",
            "orders",
            "select {{ dbt_utils.star(from=ref('orders')) }} from {{ ref('orders') }}",
        )
        .is_ok());
        assert!(ModelDefinition::validate(
            "orders",
            "models/orders.sql",
            "orders",
            "{{ config(pre_hook='select 1') }} select 1",
        )
        .is_err());
    }

    #[test]
    fn validates_only_the_controlled_dbt_test_subset() {
        let tests = vec![
            DbtTestDefinition {
                kind: "not_null".into(),
                column: "id".into(),
                values: None,
            },
            DbtTestDefinition {
                kind: "accepted_values".into(),
                column: "status".into(),
                values: Some(vec!["open".into(), "closed".into()]),
            },
        ];
        assert!(ModelDefinition::validate_with_tests(
            "orders",
            "models/orders.sql",
            "orders",
            "select 1",
            tests
        )
        .is_ok());
        assert!(ModelDefinition::validate_with_tests(
            "orders",
            "models/orders.sql",
            "orders",
            "select 1",
            vec![DbtTestDefinition {
                kind: "relationships".into(),
                column: "id".into(),
                values: None
            }]
        )
        .is_err());
    }
}
