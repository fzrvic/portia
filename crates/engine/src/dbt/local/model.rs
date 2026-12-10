use crate::dbt::model::{DbtTestDefinition, ModelDefinition};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalProject {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub latest_revision_id: Option<Uuid>,
    pub created_at: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionModel {
    pub id: Uuid,
    pub name: String,
    pub sql: String,
    pub tests: Vec<DbtTestDefinition>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalRevision {
    pub id: Uuid,
    pub project_id: Uuid,
    pub models: Vec<RevisionModel>,
    pub created_at: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildInput {
    pub project_id: Uuid,
    pub revision_id: Uuid,
    pub model_id: Uuid,
}
impl RevisionModel {
    pub fn validate(name: &str, sql: &str, tests: Vec<DbtTestDefinition>) -> Result<Self, String> {
        let name = name.trim();
        let mut validated = ModelDefinition::validate_with_tests(
            name,
            format!("models/{name}.sql"),
            name,
            sql,
            tests,
        )?;
        validated.sql = super::sql::normalize_model_sql(&validated.sql)?;
        if validated.sql.len() > 256 * 1024 {
            return Err("Local dbt model SQL exceeds 256 KiB".into());
        }
        validate_local_template(&validated.sql)?;
        if validated
            .tests
            .iter()
            .flat_map(|test| test.values.iter().flatten())
            .any(|value| {
                value.contains("{{")
                    || value.contains("{%")
                    || value.contains("}}")
                    || value.contains("%}")
            })
        {
            return Err("Local dbt test values must not contain template delimiters".into());
        }
        Ok(Self {
            id: Uuid::new_v4(),
            name: validated.name,
            sql: validated.sql,
            tests: validated.tests,
        })
    }
}
/// Desktop supports controlled builtins. Package macros require a future vendored bundle.
/// Restrict literal arguments to prevent nested Python/Jinja calls in builtin arguments.
fn validate_local_template(sql: &str) -> Result<(), String> {
    let mut remaining = sql;
    while let Some(start) = remaining.find("{{") {
        let expression = &remaining[start + 2..];
        let end = expression.find("}}").ok_or("Unclosed dbt expression")?;
        let expression = expression[..end].trim();
        if !expression.starts_with("config(") {
            let (name, args) = expression
                .split_once('(')
                .ok_or("Invalid local dbt expression")?;
            let args = args
                .strip_suffix(')')
                .ok_or("Invalid local dbt expression")?;
            let arguments = args.split(',').map(str::trim).collect::<Vec<_>>();
            let count=match name.trim(){"ref"|"var"=>1,"source"=>2,_=>return Err("Local dbt supports ref, source, var and controlled config; package macros need a vendored bundle".into())};
            if arguments.len() != count
                || arguments.iter().any(|arg| {
                    let value = arg
                        .strip_prefix('\'')
                        .and_then(|s| s.strip_suffix('\''))
                        .or_else(|| arg.strip_prefix('"').and_then(|s| s.strip_suffix('"')));
                    !value.is_some_and(|s| {
                        !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    })
                })
            {
                return Err("Local dbt builtin arguments must be literal identifiers".into());
            }
        }
        remaining = &remaining[start + 2 + end + 2..];
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_models_reuse_policy_and_reject_nested_template_execution() {
        assert!(
            RevisionModel::validate("orders", "select * from {{ ref('base') }}", vec![]).is_ok()
        );
        assert!(RevisionModel::validate(
            "orders",
            "{{ config(materialized='table') }} select 1",
            vec![]
        )
        .is_ok());
        assert!(RevisionModel::validate(
            "orders",
            "select {{ ref(modules.os.system('x')) }}",
            vec![]
        )
        .is_err());
        assert!(RevisionModel::validate(
            "orders",
            "{{ config(pre_hook='select 1') }} select 1",
            vec![]
        )
        .is_err());
        assert!(RevisionModel::validate("../orders", "select 1", vec![]).is_err());
    }
}
