use rmcp::{model::*, ErrorData as McpError};
use uuid::Uuid;

use super::{
    error::{invalid, mcp_error},
    McpServer,
};

pub(super) fn templates() -> ListResourceTemplatesResult {
    let json_template =
        |uri, name| ResourceTemplate::new(uri, name).with_mime_type("application/json");
    ListResourceTemplatesResult::with_all_items(vec![
        json_template("portia://workspaces/{workspace_id}", "workspace"),
        json_template(
            "portia://workspaces/{workspace_id}/environments",
            "environments",
        ),
        json_template(
            "portia://workspaces/{workspace_id}/environments/{environment_id}/schema",
            "environment-schema",
        ),
        json_template("portia://workspaces/{workspace_id}/raw", "raw-assets"),
        json_template(
            "portia://workspaces/{workspace_id}/raw/{asset_id}/files",
            "raw-files",
        ),
        json_template("portia://workspaces/{workspace_id}/lake", "lake-tables"),
        json_template(
            "portia://workspaces/{workspace_id}/lake/{table_id}/origin",
            "lake-table-origin",
        ),
        json_template(
            "portia://workspaces/{workspace_id}/lake/refresh-state",
            "lake-refresh-state",
        ),
        json_template("portia://workspaces/{workspace_id}/datasets", "datasets"),
        json_template(
            "portia://workspaces/{workspace_id}/dbt/projects",
            "dbt-projects",
        ),
        json_template(
            "portia://workspaces/{workspace_id}/dbt/projects/{project_id}/models",
            "dbt-models",
        ),
        json_template(
            "portia://workspaces/{workspace_id}/dbt/projects/{project_id}/models/{model_id}",
            "dbt-model",
        ),
        json_template(
            "portia://workspaces/{workspace_id}/dbt/projects/{project_id}/revisions",
            "dbt-project-revisions",
        ),
        json_template(
            "portia://workspaces/{workspace_id}/dbt/materializations",
            "dbt-materializations",
        ),
        json_template(
            "portia://workspaces/{workspace_id}/dbt/materializations/{run_id}",
            "dbt-materialization",
        ),
        json_template(
            "portia://workspaces/{workspace_id}/executions",
            "executions",
        ),
        json_template(
            "portia://workspaces/{workspace_id}/executions/{execution_id}",
            "execution",
        ),
        json_template(
            "portia://workspaces/{workspace_id}/executions/{execution_id}/result",
            "execution-result",
        ),
    ])
}

pub(super) fn list() -> ListResourcesResult {
    ListResourcesResult::with_all_items(vec![
        Resource::new("portia://workspaces", "workspaces").with_mime_type("application/json")
    ])
}

pub(super) async fn read(
    server: &McpServer,
    uri: String,
) -> Result<ReadResourceResponse, McpError> {
    let parts: Vec<&str> = uri.trim_start_matches("portia://").split('/').collect();
    let value = if uri == "portia://workspaces" {
        serde_json::to_value(
            server
                .state
                .workspace_repo
                .list()
                .await
                .map_err(mcp_error)?,
        )
        .map_err(|e| mcp_error(e.to_string()))?
    } else if parts.first() == Some(&"workspaces") && parts.len() >= 2 {
        let workspace_id =
            Uuid::parse_str(parts[1]).map_err(|_| invalid("Invalid workspace ID"))?;
        match parts.as_slice() {
            ["workspaces", _] => serde_json::to_value(
                server
                    .state
                    .workspace_repo
                    .details(workspace_id)
                    .await
                    .map_err(mcp_error)?
                    .ok_or_else(|| invalid("Workspace not found"))?,
            )
            .map_err(|e| mcp_error(e.to_string()))?,
            ["workspaces", _, "environments"] => serde_json::to_value(
                server
                    .state
                    .environment_repo
                    .list(workspace_id)
                    .await
                    .map_err(mcp_error)?,
            )
            .map_err(|e| mcp_error(e.to_string()))?,
            ["workspaces", _, "environments", env_id, "schema"] => {
                let env_id =
                    Uuid::parse_str(env_id).map_err(|_| invalid("Invalid environment ID"))?;
                let service = crate::environments::EnvironmentService::with_dependencies(
                    server.state.environment_repo.clone(),
                    server.state.environment_schema_inspector.clone(),
                    server.state.environment_database_provisioner.clone(),
                );
                let schema = service
                    .get_schema(workspace_id, env_id)
                    .await
                    .map_err(mcp_error)?;
                serde_json::to_value(schema).map_err(|e| mcp_error(e.to_string()))?
            }
            ["workspaces", _, "raw"] => serde_json::to_value(
                server
                    .state
                    .raw_repo
                    .list_assets(workspace_id)
                    .await
                    .map_err(mcp_error)?,
            )
            .map_err(|e| mcp_error(e.to_string()))?,
            ["workspaces", _, "raw", asset_id, "files"] => {
                let asset_id =
                    Uuid::parse_str(asset_id).map_err(|_| invalid("Invalid asset ID"))?;
                server
                    .state
                    .raw_repo
                    .find_raw_asset(workspace_id, asset_id)
                    .await
                    .map_err(mcp_error)?
                    .ok_or_else(|| invalid("Raw asset not found"))?;
                serde_json::to_value(
                    server
                        .state
                        .raw_repo
                        .list_files(asset_id)
                        .await
                        .map_err(mcp_error)?,
                )
                .map_err(|e| mcp_error(e.to_string()))?
            }
            ["workspaces", _, "lake"] => serde_json::to_value(
                server
                    .state
                    .lake_repo
                    .list_lake_tables(workspace_id)
                    .await
                    .map_err(mcp_error)?,
            )
            .map_err(|e| mcp_error(e.to_string()))?,
            ["workspaces", _, "lake", table_id, "origin"] => serde_json::to_value(
                server
                    .state
                    .lake_repo
                    .find_lake_table_origin(
                        workspace_id,
                        Uuid::parse_str(table_id).map_err(|_| invalid("Invalid Lake table ID"))?,
                    )
                    .await
                    .map_err(mcp_error)?
                    .ok_or_else(|| invalid("Lake table origin not found"))?,
            )
            .map_err(|e| mcp_error(e.to_string()))?,
            ["workspaces", _, "lake", "refresh-state"] => serde_json::to_value(
                server
                    .state
                    .workspace_lake_refresh_repo
                    .list_applied_revisions(workspace_id)
                    .await
                    .map_err(mcp_error)?,
            )
            .map_err(|e| mcp_error(e.to_string()))?,

            ["workspaces", _, "datasets"] => serde_json::to_value(
                server
                    .state
                    .dataset_repo
                    .list(workspace_id)
                    .await
                    .map_err(mcp_error)?,
            )
            .map_err(|e| mcp_error(e.to_string()))?,
            ["workspaces", _, "dbt", "projects"] => {
                let projects = server
                    .state
                    .dbt_project_repo
                    .list_projects(workspace_id)
                    .await
                    .map_err(|e| mcp_error(e.to_string()))?;
                let results: Vec<super::types::DbtProjectResult> =
                    projects.into_iter().map(Into::into).collect();
                serde_json::to_value(results).map_err(|e| mcp_error(e.to_string()))?
            }
            ["workspaces", _, "dbt", "projects", project_id, "models"] => {
                let models = server
                    .state
                    .dbt_project_repo
                    .list_models(
                        workspace_id,
                        Uuid::parse_str(project_id)
                            .map_err(|_| invalid("Invalid dbt project ID"))?,
                    )
                    .await
                    .map_err(|e| mcp_error(e.to_string()))?;
                let results: Vec<super::types::DbtModelResult> =
                    models.into_iter().map(Into::into).collect();
                serde_json::to_value(results).map_err(|e| mcp_error(e.to_string()))?
            }
            ["workspaces", _, "dbt", "projects", project_id, "models", model_id] => {
                let model = server
                    .state
                    .dbt_project_repo
                    .find_model(
                        workspace_id,
                        Uuid::parse_str(project_id)
                            .map_err(|_| invalid("Invalid dbt project ID"))?,
                        Uuid::parse_str(model_id).map_err(|_| invalid("Invalid dbt model ID"))?,
                    )
                    .await
                    .map_err(|e| mcp_error(e.to_string()))?
                    .ok_or_else(|| invalid("dbt model not found"))?;
                let result = super::types::DbtModelResult::from(model);
                serde_json::to_value(result).map_err(|e| mcp_error(e.to_string()))?
            }
            ["workspaces", _, "dbt", "projects", project_id, "revisions"] => {
                let revisions = server
                    .state
                    .dbt_project_repo
                    .list_revisions(
                        workspace_id,
                        Uuid::parse_str(project_id)
                            .map_err(|_| invalid("Invalid dbt project ID"))?,
                    )
                    .await
                    .map_err(|e| mcp_error(e.to_string()))?;
                let results: Vec<super::types::DbtProjectRevisionResult> =
                    revisions.into_iter().map(Into::into).collect();
                serde_json::to_value(results).map_err(|e| mcp_error(e.to_string()))?
            }
            ["workspaces", _, "dbt", "materializations"] => {
                let runs = server
                    .state
                    .dbt_materialization_repo
                    .list(workspace_id)
                    .await
                    .map_err(|e| mcp_error(e.to_string()))?;
                let results: Vec<super::types::DbtMaterializationRunResult> =
                    runs.into_iter().map(Into::into).collect();
                serde_json::to_value(results).map_err(|e| mcp_error(e.to_string()))?
            }
            ["workspaces", _, "dbt", "materializations", run_id] => {
                let run = server
                    .state
                    .dbt_materialization_repo
                    .find(
                        workspace_id,
                        Uuid::parse_str(run_id)
                            .map_err(|_| invalid("Invalid dbt materialization run ID"))?,
                    )
                    .await
                    .map_err(|e| mcp_error(e.to_string()))?
                    .ok_or_else(|| invalid("dbt materialization run not found"))?;
                let result = super::types::DbtMaterializationRunResult::from(run);
                serde_json::to_value(result).map_err(|e| mcp_error(e.to_string()))?
            }
            ["workspaces", _, "executions"] => serde_json::to_value(
                server
                    .state
                    .query_execution_repo
                    .list(workspace_id)
                    .await
                    .map_err(|e| mcp_error(e.to_string()))?,
            )
            .map_err(|e| mcp_error(e.to_string()))?,
            ["workspaces", _, "executions", execution_id] => serde_json::to_value(
                server
                    .state
                    .query_execution_repo
                    .get(
                        workspace_id,
                        Uuid::parse_str(execution_id)
                            .map_err(|_| invalid("Invalid execution ID"))?,
                    )
                    .await
                    .map_err(|e| mcp_error(e.to_string()))?
                    .ok_or_else(|| invalid("Execution not found"))?,
            )
            .map_err(|e| mcp_error(e.to_string()))?,
            ["workspaces", _, "executions", execution_id, "result"] => serde_json::to_value(
                server
                    .state
                    .query_execution_repo
                    .result(
                        workspace_id,
                        Uuid::parse_str(execution_id)
                            .map_err(|_| invalid("Invalid execution ID"))?,
                    )
                    .await
                    .map_err(|e| mcp_error(e.to_string()))?
                    .ok_or_else(|| invalid("Execution not found"))?,
            )
            .map_err(|e| mcp_error(e.to_string()))?,
            _ => {
                return Err(McpError::resource_not_found(
                    "Unknown Portia resource",
                    None,
                ))
            }
        }
    } else {
        return Err(McpError::resource_not_found(
            "Unknown Portia resource",
            None,
        ));
    };
    let text = serde_json::to_string_pretty(&value).map_err(|e| mcp_error(e.to_string()))?;
    Ok(ReadResourceResult::new(vec![
        ResourceContents::text(text, uri).with_mime_type("application/json")
    ])
    .into())
}

#[cfg(test)]
mod tests {
    use super::{list, templates};

    #[test]
    fn resource_uris_use_portia_scheme() {
        let resources = list();
        assert!(!resources.resources.is_empty());
        for r in &resources.resources {
            assert!(r.uri.starts_with("portia://"), "unexpected uri: {}", r.uri);
            assert!(!r.uri.contains("learnsql://"));
        }

        let tmpls = templates();
        assert!(!tmpls.resource_templates.is_empty());
        for t in &tmpls.resource_templates {
            assert!(
                t.uri_template.starts_with("portia://"),
                "unexpected uri_template: {}",
                t.uri_template
            );
            assert!(!t.uri_template.contains("learnsql://"));
        }
    }
}
