use serde::Deserialize;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum LocalRequest {
    ListWorkspaces,
    GetCatalog {
        workspace_id: Uuid,
    },
    RefreshCatalog {
        workspace_id: Uuid,
    },
    CreateWorkspace {
        name: String,
    },
    ListDatasets {
        workspace_id: Uuid,
    },
    ListEnvironments {
        workspace_id: Uuid,
    },
    ChangeDataset {
        workspace_id: Uuid,
        change: portia_engine::datasets::local::model::DatasetMutation,
    },
    SubmitQuery {
        workspace_id: Uuid,
        sql: String,
        #[serde(default)]
        environment_id: Option<Uuid>,
    },
    ImportSqlite {
        workspace_id: Uuid,
        source: PathBuf,
        table: String,
    },
    ListDbtProjects {
        workspace_id: Uuid,
    },
    CreateDbtProject {
        workspace_id: Uuid,
        name: String,
    },
    GetDbtRevision {
        workspace_id: Uuid,
        project_id: Uuid,
        revision_id: Option<Uuid>,
    },
    SaveDbtModel {
        workspace_id: Uuid,
        project_id: Uuid,
        expected_revision_id: Option<Uuid>,
        name: String,
        sql: String,
        tests: Vec<portia_engine::dbt::model::DbtTestDefinition>,
    },
    BuildDbt {
        workspace_id: Uuid,
        project_id: Uuid,
        revision_id: Uuid,
        model_id: Uuid,
    },
    GetDbtArtifact {
        workspace_id: Uuid,
        task_id: Uuid,
        kind: portia_engine::dbt::local::artifacts::ArtifactKind,
    },
    ListTasks {
        workspace_id: Uuid,
    },
    GetTask {
        workspace_id: Uuid,
        task_id: Uuid,
    },
    CancelTask {
        workspace_id: Uuid,
        task_id: Uuid,
    },
}
