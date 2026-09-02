use std::collections::HashMap;

use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct CreateWorkspaceInput {
    pub(super) name: String,
    pub(super) description: Option<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct DeleteWorkspaceInput {
    pub(super) workspace_id: Uuid,
    pub(super) expected_name: String,
    pub(super) confirm: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct CreateEnvironmentInput {
    pub(super) workspace_id: Uuid,
    pub(super) name: String,
    pub(super) provider_type: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct ExecuteSqlInput {
    pub(super) workspace_id: Uuid,
    pub(super) environment_id: Uuid,
    pub(super) sql: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct EntityDeleteInput {
    pub(super) workspace_id: Uuid,
    pub(super) id: Uuid,
    pub(super) expected_name: String,
    pub(super) confirm: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct KaggleSearchInput {
    pub(super) query: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct KaggleImportInput {
    pub(super) workspace_id: Uuid,
    pub(super) dataset_ref: String,
    pub(super) file_name: String,
    pub(super) name: Option<String>,
    pub(super) description: Option<String>,
    pub(super) terms_acknowledged: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct DriveImportInput {
    pub(super) workspace_id: Uuid,
    pub(super) file_id: String,
    pub(super) file_name: String,
    pub(super) name: Option<String>,
    pub(super) description: Option<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct LakeImportInput {
    pub(super) workspace_id: Uuid,
    pub(super) raw_file_ids: Vec<Uuid>,
    #[serde(default)]
    pub(super) table_names: HashMap<Uuid, String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct DatasetCreateInput {
    pub(super) workspace_id: Uuid,
    pub(super) name: String,
    pub(super) description: Option<String>,
    pub(super) lake_table_ids: Vec<Uuid>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct DatasetUpdateInput {
    pub(super) workspace_id: Uuid,
    pub(super) dataset_id: Uuid,
    pub(super) description: Option<String>,
    pub(super) lake_table_ids: Vec<Uuid>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct SaveQueryInput {
    pub(super) workspace_id: Uuid,
    pub(super) execution_id: Uuid,
    pub(super) name: String,
    pub(super) dataset_id: Option<Uuid>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct CreateDbtProjectInput {
    pub(super) workspace_id: Uuid,
    pub(super) name: String,
    pub(super) description: Option<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct DeleteDbtProjectInput {
    pub(super) workspace_id: Uuid,
    pub(super) project_id: Uuid,
    pub(super) expected_name: String,
    pub(super) confirm: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct UpdateDbtProjectInput {
    pub(super) workspace_id: Uuid,
    pub(super) project_id: Uuid,
    pub(super) name: String,
    pub(super) description: Option<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct DbtModelInput {
    pub(super) workspace_id: Uuid,
    pub(super) project_id: Uuid,
    pub(super) model_id: Option<Uuid>,
    pub(super) name: String,
    pub(super) path: String,
    pub(super) lake_table_name: String,
    pub(super) sql: String,
    #[serde(default)]
    pub(super) tests: Vec<DbtTestInput>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct DbtTestInput {
    #[serde(rename = "type")]
    pub(super) kind: String,
    pub(super) column: String,
    pub(super) values: Option<Vec<String>>,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct DeleteDbtModelInput {
    pub(super) workspace_id: Uuid,
    pub(super) project_id: Uuid,
    pub(super) model_id: Uuid,
    pub(super) expected_name: String,
    pub(super) confirm: bool,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct StartDbtMaterializationInput {
    pub(super) workspace_id: Uuid,
    pub(super) project_id: Uuid,
    pub(super) model_id: Uuid,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct GetDbtMaterializationInput {
    pub(super) workspace_id: Uuid,
    pub(super) run_id: Uuid,
}
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct CancelDbtMaterializationInput {
    pub(super) workspace_id: Uuid,
    pub(super) run_id: Uuid,
}

#[derive(Debug, Clone, serde::Serialize, JsonSchema)]
pub(super) struct DbtProjectResult {
    pub(super) id: Uuid,
    pub(super) workspace_id: Uuid,
    pub(super) name: String,
    pub(super) description: Option<String>,
    pub(super) current_revision_id: Option<Uuid>,
    pub(super) created_at: chrono::DateTime<chrono::Utc>,
    pub(super) updated_at: chrono::DateTime<chrono::Utc>,
}

impl From<crate::application::ports::dbt::DbtProject> for DbtProjectResult {
    fn from(project: crate::application::ports::dbt::DbtProject) -> Self {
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
pub(super) struct DbtProjectRevisionResult {
    pub(super) id: Uuid,
    pub(super) project_id: Uuid,
    pub(super) revision_number: i32,
    pub(super) storage_prefix: String,
    pub(super) status: String,
    pub(super) created_at: chrono::DateTime<chrono::Utc>,
    pub(super) published_at: Option<chrono::DateTime<chrono::Utc>>,
    pub(super) storage_purged_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl From<crate::application::ports::dbt::DbtProjectRevision> for DbtProjectRevisionResult {
    fn from(revision: crate::application::ports::dbt::DbtProjectRevision) -> Self {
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
pub(super) struct DbtModelResult {
    pub(super) id: Uuid,
    pub(super) project_id: Uuid,
    pub(super) revision_id: Option<Uuid>,
    pub(super) name: String,
    pub(super) path: String,
    pub(super) lake_table_name: String,
    pub(super) enabled: bool,
    pub(super) test_definitions: serde_json::Value,
    pub(super) created_at: chrono::DateTime<chrono::Utc>,
    pub(super) updated_at: chrono::DateTime<chrono::Utc>,
}

impl From<crate::application::ports::dbt::DbtModel> for DbtModelResult {
    fn from(model: crate::application::ports::dbt::DbtModel) -> Self {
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
pub(super) struct DbtMaterializationRunResult {
    pub(super) id: Uuid,
    pub(super) workspace_id: Uuid,
    pub(super) project_id: Uuid,
    pub(super) revision_id: Uuid,
    pub(super) model_id: Uuid,
    pub(super) workflow_id: String,
    pub(super) status: String,
    pub(super) relation_name: Option<String>,
    pub(super) target_database_path: Option<String>,
    pub(super) manifest_key: Option<String>,
    pub(super) run_results_key: Option<String>,
    pub(super) logs_key: Option<String>,
    pub(super) error_message: Option<String>,
    pub(super) created_at: chrono::DateTime<chrono::Utc>,
    pub(super) started_at: Option<chrono::DateTime<chrono::Utc>>,
    pub(super) completed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub(super) artifacts_purged_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl From<crate::application::ports::dbt::DbtMaterializationRun> for DbtMaterializationRunResult {
    fn from(run: crate::application::ports::dbt::DbtMaterializationRun) -> Self {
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
