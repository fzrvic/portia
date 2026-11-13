use crate::modules::dbt::{
    model::{DbtMaterializationRun, DbtModel, DbtProject, DbtTestDefinition, ModelDefinition},
    service::{DbtProjectApplicationService, StartMaterializationError},
};
use crate::routes::{bad, internal_error_string, ApiResult};
use crate::AppState;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct CreateDbtProjectReq {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDbtProjectReq {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDbtModelReq {
    pub name: String,
    pub path: String,
    pub lake_table_name: String,
    pub sql: String,
    #[serde(default)]
    pub tests: Vec<DbtTestDefinition>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DbtProjectResponse {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub current_revision_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<DbtProject> for DbtProjectResponse {
    fn from(project: DbtProject) -> Self {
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

#[derive(Debug, Clone, Serialize)]
pub struct DbtModelResponse {
    pub id: Uuid,
    pub project_id: Uuid,
    pub revision_id: Option<Uuid>,
    pub name: String,
    pub path: String,
    pub lake_table_name: String,
    pub enabled: bool,
    pub test_definitions: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<DbtModel> for DbtModelResponse {
    fn from(model: DbtModel) -> Self {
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

#[derive(Debug, Clone, Serialize)]
pub struct DbtMaterializationRunResponse {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Uuid,
    pub revision_id: Uuid,
    pub model_id: Uuid,
    pub workflow_id: String,
    pub status: String,
    pub relation_name: Option<String>,
    pub target_database_path: Option<String>,
    pub manifest_key: Option<String>,
    pub run_results_key: Option<String>,
    pub logs_key: Option<String>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub artifacts_purged_at: Option<DateTime<Utc>>,
}

impl From<DbtMaterializationRun> for DbtMaterializationRunResponse {
    fn from(run: DbtMaterializationRun) -> Self {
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

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/workspaces/:workspace_id/dbt/projects",
            get(list_projects).post(create_project),
        )
        .route(
            "/api/workspaces/:workspace_id/dbt/projects/:project_id",
            get(get_project)
                .patch(update_project)
                .delete(delete_project),
        )
        .route(
            "/api/workspaces/:workspace_id/dbt/projects/:project_id/models",
            get(list_models).post(create_model),
        )
        .route(
            "/api/workspaces/:workspace_id/dbt/projects/:project_id/models/:model_id",
            get(get_model).patch(update_model).delete(delete_model),
        )
        .route("/api/workspaces/:workspace_id/dbt/projects/:project_id/models/:model_id/materializations", axum::routing::post(start_materialization))
        .route("/api/workspaces/:workspace_id/dbt/materializations/:run_id", get(get_materialization))
        .route("/api/workspaces/:workspace_id/dbt/materializations/:run_id/cancel", axum::routing::post(cancel_materialization))
}

fn service(state: &AppState) -> DbtProjectApplicationService {
    DbtProjectApplicationService::new(
        state.dbt_project_repo.clone(),
        state.dbt_project_store.clone(),
    )
    .with_materialization(
        state.dbt_materialization_repo.clone(),
        Some(state.workflow_dispatch_outbox_repo.clone()),
    )
}

async fn list_projects(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<DbtProjectResponse>>> {
    state
        .dbt_project_repo
        .list_projects(workspace_id)
        .await
        .map(|projects| Json(projects.into_iter().map(Into::into).collect()))
        .map_err(|error| internal_error_string(error.to_string()))
}

async fn create_project(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(request): Json<CreateDbtProjectReq>,
) -> ApiResult<(StatusCode, Json<DbtProjectResponse>)> {
    service(&state)
        .create_project(workspace_id, request.name, request.description)
        .await
        .map(|project| (StatusCode::CREATED, Json(project.into())))
        .map_err(internal_error_string)
}

async fn get_project(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DbtProjectResponse>> {
    state
        .dbt_project_repo
        .find_project(workspace_id, project_id)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?
        .map(|project| Json(project.into()))
        .ok_or((StatusCode::NOT_FOUND, "dbt project not found".to_string()))
}

async fn update_project(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<UpdateDbtProjectReq>,
) -> ApiResult<Json<DbtProjectResponse>> {
    service(&state)
        .update_project(workspace_id, project_id, request.name, request.description)
        .await
        .map_err(internal_error_string)?
        .map(|project| Json(project.into()))
        .ok_or((StatusCode::NOT_FOUND, "dbt project not found".to_string()))
}

async fn delete_project(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    if state
        .dbt_project_repo
        .project_has_active_materialization(workspace_id, project_id)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?
    {
        return Err((
            StatusCode::CONFLICT,
            "cannot delete a dbt project while a materialization is active".to_string(),
        ));
    }
    if service(&state)
        .delete_project(workspace_id, project_id)
        .await
        .map_err(internal_error_string)?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, "dbt project not found".to_string()))
    }
}

async fn list_models(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<DbtModelResponse>>> {
    state
        .dbt_project_repo
        .list_models(workspace_id, project_id)
        .await
        .map(|models| Json(models.into_iter().map(Into::into).collect()))
        .map_err(|error| internal_error_string(error.to_string()))
}

async fn create_model(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<CreateDbtModelReq>,
) -> ApiResult<(StatusCode, Json<DbtModelResponse>)> {
    let definition = ModelDefinition::validate_with_tests(
        request.name,
        request.path,
        request.lake_table_name,
        request.sql,
        request.tests,
    )
    .map_err(bad)?;
    service(&state)
        .create_model(workspace_id, project_id, definition)
        .await
        .map(|model| (StatusCode::CREATED, Json(model.into())))
        .map_err(internal_error_string)
}

async fn get_model(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id, model_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<DbtModelResponse>> {
    state
        .dbt_project_repo
        .find_model(workspace_id, project_id, model_id)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?
        .map(|model| Json(model.into()))
        .ok_or((StatusCode::NOT_FOUND, "dbt model not found".to_string()))
}

async fn delete_model(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id, model_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    if state
        .dbt_project_repo
        .has_active_materialization(workspace_id, project_id, model_id)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?
    {
        return Err((
            StatusCode::CONFLICT,
            "cannot delete a dbt model while its materialization is active".to_string(),
        ));
    }
    let deleted = service(&state)
        .delete_model(workspace_id, project_id, model_id)
        .await
        .map_err(internal_error_string)?;
    if deleted {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, "dbt model not found".to_string()))
    }
}

async fn update_model(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id, model_id)): Path<(Uuid, Uuid, Uuid)>,
    Json(request): Json<CreateDbtModelReq>,
) -> ApiResult<Json<DbtModelResponse>> {
    let definition = ModelDefinition::validate_with_tests(
        request.name,
        request.path,
        request.lake_table_name,
        request.sql,
        request.tests,
    )
    .map_err(bad)?;
    service(&state)
        .update_model(workspace_id, project_id, model_id, definition)
        .await
        .map_err(internal_error_string)?
        .map(|model| Json(model.into()))
        .ok_or((StatusCode::NOT_FOUND, "dbt model not found".to_string()))
}

async fn start_materialization(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id, model_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<(StatusCode, Json<DbtMaterializationRunResponse>)> {
    let s = service(&state);
    let run = s
        .start_materialization(workspace_id, project_id, model_id)
        .await
        .map_err(|error| match error {
            StartMaterializationError::ModelNotFound => {
                (StatusCode::NOT_FOUND, "dbt model not found".to_string())
            }
            StartMaterializationError::NoPublishedRevision => (
                StatusCode::CONFLICT,
                "dbt model has no published revision".to_string(),
            ),
            StartMaterializationError::AlreadyActive(active_id) => (
                StatusCode::CONFLICT,
                format!(
                    "a dbt materialization is already active for this workspace (run {active_id})"
                ),
            ),
            StartMaterializationError::NotConfigured => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "materialization not configured".to_string(),
            ),
            StartMaterializationError::Other(msg) => internal_error_string(msg),
        })?;

    if let Err(error) = state
        .temporal
        .start_dbt_materialization(
            crate::workflows::dbt_materialization::DbtMaterializationInput::legacy(run.id),
        )
        .await
    {
        let _ = state.dbt_materialization_repo.fail(run.id, &error).await;
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Unable to start dbt materialization: {error}"),
        ));
    }
    Ok((StatusCode::ACCEPTED, Json(run.into())))
}

async fn get_materialization(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, run_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DbtMaterializationRunResponse>> {
    state
        .dbt_materialization_repo
        .find(workspace_id, run_id)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?
        .map(|run| Json(run.into()))
        .ok_or((
            StatusCode::NOT_FOUND,
            "dbt materialization run not found".to_string(),
        ))
}

async fn cancel_materialization(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, run_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DbtMaterializationRunResponse>> {
    let run = state
        .dbt_materialization_repo
        .find(workspace_id, run_id)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?
        .ok_or((
            StatusCode::NOT_FOUND,
            "dbt materialization run not found".to_string(),
        ))?;
    if !matches!(run.status.as_str(), "QUEUED" | "RUNNING") {
        return Err((
            StatusCode::CONFLICT,
            "dbt materialization is not active".to_string(),
        ));
    }
    state
        .temporal
        .cancel_workflow(&run.workflow_id)
        .await
        .map_err(internal_error_string)?;
    state
        .dbt_materialization_repo
        .cancel(run_id, "dbt materialization cancelled by request")
        .await
        .map_err(|error| internal_error_string(error.to_string()))?;
    state
        .dbt_materialization_repo
        .find(workspace_id, run_id)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?
        .map(|run| Json(run.into()))
        .ok_or((
            StatusCode::NOT_FOUND,
            "dbt materialization run not found".to_string(),
        ))
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use serde_json::Value;
    use uuid::Uuid;

    use crate::modules::dbt::model::{
        DbtMaterializationRun, DbtModel, DbtProject, DbtProjectName, MaterializationStatus,
    };

    use super::{
        DbtMaterializationRunResponse, DbtModelResponse, DbtProjectResponse,
    };

    #[test]
    fn dbt_project_response_serializes_expected_fields() {
        let project_id: Uuid = "11111111-1111-1111-1111-111111111111".parse().unwrap();
        let workspace_id: Uuid = "22222222-2222-2222-2222-222222222222".parse().unwrap();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let response = DbtProjectResponse::from(DbtProject::new(
            project_id,
            workspace_id,
            DbtProjectName::new("analytics").unwrap(),
            None,
            None,
            now,
            now,
        ));

        let json = serde_json::to_value(response).unwrap();
        let obj = json.as_object().unwrap();
        assert_eq!(obj.len(), 7);
        assert_eq!(obj.get("name"), Some(&Value::String("analytics".into())));
        assert_eq!(obj.get("description"), Some(&Value::Null));
        assert_eq!(obj.get("current_revision_id"), Some(&Value::Null));
    }

    #[test]
    fn dbt_model_response_serializes_expected_fields() {
        let model_id: Uuid = "33333333-3333-3333-3333-333333333333".parse().unwrap();
        let project_id: Uuid = "11111111-1111-1111-1111-111111111111".parse().unwrap();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let response = DbtModelResponse::from(
            DbtModel::new(
                model_id,
                project_id,
                None,
                "orders",
                "models/orders.sql",
                "orders",
                true,
                serde_json::json!([]),
                now,
                now,
            )
            .unwrap(),
        );

        let json = serde_json::to_value(response).unwrap();
        let obj = json.as_object().unwrap();
        assert_eq!(obj.len(), 10);
        assert_eq!(obj.get("name"), Some(&Value::String("orders".into())));
        assert_eq!(obj.get("enabled"), Some(&Value::Bool(true)));
        assert_eq!(obj.get("revision_id"), Some(&Value::Null));
    }

    #[test]
    fn dbt_materialization_run_response_serializes_expected_fields() {
        let id: Uuid = "44444444-4444-4444-4444-444444444444".parse().unwrap();
        let workspace_id: Uuid = "22222222-2222-2222-2222-222222222222".parse().unwrap();
        let project_id: Uuid = "11111111-1111-1111-1111-111111111111".parse().unwrap();
        let revision_id: Uuid = "55555555-5555-5555-5555-555555555555".parse().unwrap();
        let model_id: Uuid = "33333333-3333-3333-3333-333333333333".parse().unwrap();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let response = DbtMaterializationRunResponse::from(
            DbtMaterializationRun::new(
                id,
                workspace_id,
                project_id,
                revision_id,
                model_id,
                "dbt-materialization-1",
                MaterializationStatus::Completed,
                Some("orders".to_string()),
                None,
                None,
                None,
                None,
                None,
                now,
                None,
                None,
                None,
            )
            .unwrap(),
        );

        let json = serde_json::to_value(response).unwrap();
        let obj = json.as_object().unwrap();
        assert_eq!(obj.len(), 17);
        assert_eq!(
            obj.get("id"),
            Some(&Value::String(
                "44444444-4444-4444-4444-444444444444".into()
            ))
        );
        assert_eq!(
            obj.get("relation_name"),
            Some(&Value::String("orders".into()))
        );
        assert_eq!(obj.get("target_database_path"), Some(&Value::Null));
    }
}
