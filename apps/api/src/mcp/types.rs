use std::collections::HashMap;

use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct CreateWorkspaceInput {
    pub(crate) name: String,
    pub(crate) description: Option<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct DeleteWorkspaceInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) expected_name: String,
    pub(crate) confirm: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct CreateEnvironmentInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) name: String,
    pub(crate) provider_type: crate::environments::ProviderType,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct ExecuteSqlInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) environment_id: Uuid,
    pub(crate) sql: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct EntityDeleteInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) id: Uuid,
    pub(crate) expected_name: String,
    pub(crate) confirm: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct KaggleSearchInput {
    pub(crate) query: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct KaggleImportInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) dataset_ref: String,
    pub(crate) file_name: String,
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) terms_acknowledged: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct DriveImportInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) file_id: String,
    pub(crate) file_name: String,
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct LakeImportInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) raw_file_ids: Vec<Uuid>,
    #[serde(default)]
    pub(crate) table_names: HashMap<Uuid, String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct DatasetCreateInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) lake_table_ids: Vec<Uuid>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct DatasetUpdateInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) dataset_id: Uuid,
    pub(crate) description: Option<String>,
    pub(crate) lake_table_ids: Vec<Uuid>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct SaveQueryInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) execution_id: Uuid,
    pub(crate) name: String,
    pub(crate) dataset_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct CreateDbtProjectInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct DeleteDbtProjectInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) expected_name: String,
    pub(crate) confirm: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct UpdateDbtProjectInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct DbtModelInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) model_id: Option<Uuid>,
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) lake_table_name: String,
    pub(crate) sql: String,
    #[serde(default)]
    pub(crate) tests: Vec<DbtTestInput>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct DbtTestInput {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) column: String,
    pub(crate) values: Option<Vec<String>>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct DeleteDbtModelInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) model_id: Uuid,
    pub(crate) expected_name: String,
    pub(crate) confirm: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct StartDbtMaterializationInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) model_id: Uuid,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct GetDbtMaterializationInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) run_id: Uuid,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(crate) struct CancelDbtMaterializationInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) run_id: Uuid,
}

#[derive(Debug, Clone, serde::Serialize, JsonSchema)]
pub(crate) struct DbtProjectResult {
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) current_revision_id: Option<Uuid>,
    pub(crate) created_at: chrono::DateTime<chrono::Utc>,
    pub(crate) updated_at: chrono::DateTime<chrono::Utc>,
}

impl From<crate::dbt::model::DbtProject> for DbtProjectResult {
    fn from(project: crate::dbt::model::DbtProject) -> Self {
        Self {
            id: project.id,
            workspace_id: project.workspace_id,
            name: project.name.to_string(),
            description: project.description,
            current_revision_id: project.current_revision_id,
            created_at: project.created_at,
            updated_at: project.updated_at,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, JsonSchema)]
pub(crate) struct DbtProjectRevisionResult {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) revision_number: i32,
    pub(crate) storage_prefix: String,
    pub(crate) status: String,
    pub(crate) created_at: chrono::DateTime<chrono::Utc>,
    pub(crate) published_at: Option<chrono::DateTime<chrono::Utc>>,
    pub(crate) storage_purged_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl From<crate::dbt::model::DbtProjectRevision> for DbtProjectRevisionResult {
    fn from(revision: crate::dbt::model::DbtProjectRevision) -> Self {
        Self {
            id: revision.id,
            project_id: revision.project_id,
            revision_number: revision.revision_number,
            storage_prefix: revision.storage_prefix,
            status: revision.status.to_string(),
            created_at: revision.created_at,
            published_at: revision.published_at,
            storage_purged_at: revision.storage_purged_at,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, JsonSchema)]
pub(crate) struct DbtModelResult {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) revision_id: Option<Uuid>,
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) lake_table_name: String,
    pub(crate) enabled: bool,
    pub(crate) test_definitions: serde_json::Value,
    pub(crate) created_at: chrono::DateTime<chrono::Utc>,
    pub(crate) updated_at: chrono::DateTime<chrono::Utc>,
}

impl From<crate::dbt::model::DbtModel> for DbtModelResult {
    fn from(model: crate::dbt::model::DbtModel) -> Self {
        Self {
            id: model.id,
            project_id: model.project_id,
            revision_id: model.revision_id,
            name: model.name,
            path: model.path,
            lake_table_name: model.lake_table_name,
            enabled: model.enabled,
            test_definitions: model.test_definitions,
            created_at: model.created_at,
            updated_at: model.updated_at,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, JsonSchema)]
pub(crate) struct DbtMaterializationRunResult {
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) revision_id: Uuid,
    pub(crate) model_id: Uuid,
    pub(crate) workflow_id: String,
    pub(crate) status: String,
    pub(crate) relation_name: Option<String>,
    pub(crate) target_database_path: Option<String>,
    pub(crate) manifest_key: Option<String>,
    pub(crate) run_results_key: Option<String>,
    pub(crate) logs_key: Option<String>,
    pub(crate) error_message: Option<String>,
    pub(crate) created_at: chrono::DateTime<chrono::Utc>,
    pub(crate) started_at: Option<chrono::DateTime<chrono::Utc>>,
    pub(crate) completed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub(crate) artifacts_purged_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl From<crate::dbt::model::DbtMaterializationRun> for DbtMaterializationRunResult {
    fn from(run: crate::dbt::model::DbtMaterializationRun) -> Self {
        Self {
            id: run.id,
            workspace_id: run.workspace_id,
            project_id: run.project_id,
            revision_id: run.revision_id,
            model_id: run.model_id,
            workflow_id: run.workflow_id,
            status: run.status.to_string(),
            relation_name: run.relation_name,
            target_database_path: run.target_database_path,
            manifest_key: run.manifest_key,
            run_results_key: run.run_results_key,
            logs_key: run.logs_key,
            error_message: run.error_message,
            created_at: run.created_at,
            started_at: run.started_at,
            completed_at: run.completed_at,
            artifacts_purged_at: run.artifacts_purged_at,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct UrlImportInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) url: String,
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) file_name: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct UrlImportStatusInput {
    pub(crate) workspace_id: Uuid,
    pub(crate) job_id: Uuid,
}
