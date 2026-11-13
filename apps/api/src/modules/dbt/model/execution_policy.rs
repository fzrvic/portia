//! Stateless policy for the deliberately small dbt/Jinja surface supported by
//! LearnSQL.  Package contents are vendored by platform operators; model
//! authors can only invoke the approved package namespaces.

pub const APPROVED_PACKAGES: [&str; 6] = [
    "dbt_utils",
    "audit_helper",
    "codegen",
    "dbt_external_tables",
    "dbt_expectations",
    "dbt_project_evaluator",
];

const SAFE_BUILTINS: [&str; 3] = ["ref", "source", "var"];

pub fn validate_model_template(sql: &str) -> Result<(), String> {
    if sql.contains("{%") || sql.contains("%}") {
        return Err("dbt statement blocks and hooks are not allowed".to_string());
    }

    let mut remainder = sql;
    while let Some(start) = remainder.find("{{") {
        let after_open = &remainder[start + 2..];
        let end = after_open
            .find("}}")
            .ok_or_else(|| "dbt template expression is not closed".to_string())?;
        validate_expression(&after_open[..end])?;
        remainder = &after_open[end + 2..];
    }
    if remainder.contains("}}") {
        return Err("dbt template expression has an unexpected closing delimiter".to_string());
    }
    Ok(())
}

fn validate_expression(expression: &str) -> Result<(), String> {
    let expression = expression.trim();
    if expression.is_empty()
        || expression.contains(['{', '}', ';', '|'])
        || expression.contains("__")
    {
        return Err("dbt template expression is not permitted".to_string());
    }
    let name = expression
        .split_once('(')
        .map(|(name, _)| name.trim())
        .ok_or_else(|| "dbt template expression must be a macro call".to_string())?;
    if !expression.ends_with(')') {
        return Err("dbt template expression must be a macro call".to_string());
    }
    if SAFE_BUILTINS.contains(&name) {
        Ok(())
    } else if name == "config" {
        validate_materialization_config(expression)
    } else {
        let Some((package, macro_name)) = name.split_once('.') else {
            return Err("only approved dbt package macros are allowed".to_string());
        };
        if APPROVED_PACKAGES.contains(&package) && is_identifier(macro_name) {
            Ok(())
        } else {
            Err("dbt package macro is not approved".to_string())
        }
    }
}

fn validate_materialization_config(expression: &str) -> Result<(), String> {
    let arguments = expression
        .strip_prefix("config(")
        .and_then(|value| value.strip_suffix(')'))
        .map(str::trim)
        .ok_or_else(|| "dbt config expression is invalid".to_string())?;
    let mut options = std::collections::BTreeMap::new();
    for argument in arguments.split(',') {
        let Some((key, value)) = argument.split_once('=') else {
            return Err("dbt config arguments must use key=value".to_string());
        };
        let key = key.trim();
        if !matches!(key, "materialized" | "unique_key" | "incremental_strategy")
            || options.insert(key, unquote(value.trim())?).is_some()
        {
            return Err("dbt config contains an unsupported or duplicate option".to_string());
        }
    }
    match options.get("materialized").map(String::as_str) {
        Some("table") if options.len() == 1 => Ok(()),
        Some("incremental") if options.len() == 1 => Ok(()),
        Some("incremental")
            if options.get("incremental_strategy").is_some_and(|value| value == "delete+insert")
                && options.get("unique_key").is_some_and(|value| is_identifier(value)) =>
        {
            Ok(())
        }
        _ => Err("only table, incremental, or incremental delete+insert with an identifier unique_key is allowed".to_string()),
    }
}

fn unquote(value: &str) -> Result<String, String> {
    let Some(value) = value
        .strip_prefix('\'')
        .and_then(|value| value.strip_suffix('\''))
        .or_else(|| {
            value
                .strip_prefix('\"')
                .and_then(|value| value.strip_suffix('\"'))
        })
    else {
        return Err("dbt config values must be quoted strings".to_string());
    };
    if value.is_empty() || value.contains(['\'', '\"']) {
        return Err("dbt config values must be simple quoted strings".to_string());
    }
    Ok(value.to_string())
}

fn is_identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

#[cfg(test)]
mod tests {
    use super::validate_model_template;

    #[test]
    fn permits_safe_builtins_and_approved_package_macros() {
        assert!(validate_model_template("select * from {{ ref('orders') }}").is_ok());
        assert!(validate_model_template("select {{ dbt_utils.star(from=ref('orders')) }}").is_ok());
        assert!(
            validate_model_template("{{ config(materialized='incremental') }} select 1").is_ok()
        );
        assert!(validate_model_template("{{ config(materialized='incremental', incremental_strategy='delete+insert', unique_key='id') }} select 1").is_ok());
    }

    #[test]
    fn rejects_hooks_statement_blocks_and_unapproved_packages() {
        assert!(validate_model_template("{% set x = 1 %} select 1").is_err());
        assert!(validate_model_template("{{ config(pre_hook='select 1') }} select 1").is_err());
        assert!(validate_model_template("{{ config(alias='unsafe') }} select 1").is_err());
        assert!(validate_model_template(
            "{{ config(materialized='incremental', unique_key='id') }} select 1"
        )
        .is_err());
        assert!(validate_model_template("{{ config(materialized='incremental', incremental_strategy='merge', unique_key='id') }} select 1").is_err());
        assert!(validate_model_template("{{ evil.run() }}").is_err());
    }
}
