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
pub(super) struct UploadRawInput {
    pub(super) workspace_id: Uuid,
    pub(super) path: String,
    pub(super) name: String,
    pub(super) description: Option<String>,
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
