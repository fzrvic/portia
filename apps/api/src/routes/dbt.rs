use super::{bad, internal_error_string, ApiResult};
use crate::{
    application::{
        dbt::DbtProjectApplicationService,
        ports::dbt::{DbtMaterializationRun, DbtModel, DbtProject},
    },
    domain::transformation::ModelDefinition,
    models::{CreateDbtModelReq, CreateDbtProjectReq, UpdateDbtProjectReq},
    AppState,
};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use std::sync::Arc;
use uuid::Uuid;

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
}

async fn list_projects(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<DbtProject>>> {
    state
        .dbt_project_repo
        .list_projects(workspace_id)
        .await
        .map(Json)
        .map_err(|error| internal_error_string(error.to_string()))
}
async fn create_project(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(request): Json<CreateDbtProjectReq>,
) -> ApiResult<(StatusCode, Json<DbtProject>)> {
    service(&state)
        .create_project(workspace_id, request.name, request.description)
        .await
        .map(|project| (StatusCode::CREATED, Json(project)))
        .map_err(internal_error_string)
}
async fn get_project(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DbtProject>> {
    state
        .dbt_project_repo
        .find_project(workspace_id, project_id)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "dbt project not found".to_string()))
}
async fn update_project(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<UpdateDbtProjectReq>,
) -> ApiResult<Json<DbtProject>> {
    service(&state)
        .update_project(workspace_id, project_id, request.name, request.description)
        .await
        .map_err(internal_error_string)?
        .map(Json)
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
) -> ApiResult<Json<Vec<DbtModel>>> {
    state
        .dbt_project_repo
        .list_models(workspace_id, project_id)
        .await
        .map(Json)
        .map_err(|error| internal_error_string(error.to_string()))
}
async fn create_model(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<CreateDbtModelReq>,
) -> ApiResult<(StatusCode, Json<DbtModel>)> {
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
        .map(|model| (StatusCode::CREATED, Json(model)))
        .map_err(internal_error_string)
}
async fn get_model(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id, model_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<DbtModel>> {
    state
        .dbt_project_repo
        .find_model(workspace_id, project_id, model_id)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?
        .map(Json)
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
) -> ApiResult<Json<DbtModel>> {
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
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "dbt model not found".to_string()))
}

async fn start_materialization(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, project_id, model_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<(StatusCode, Json<DbtMaterializationRun>)> {
    let model = state
        .dbt_project_repo
        .find_model(workspace_id, project_id, model_id)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?
        .ok_or((StatusCode::NOT_FOUND, "dbt model not found".to_string()))?;
    let revision_id = model.revision_id.ok_or((
        StatusCode::CONFLICT,
        "dbt model has no published revision".to_string(),
    ))?;
    let run_id = Uuid::new_v4();
    let run = state
        .dbt_materialization_repo
        .create(
            run_id,
            workspace_id,
            project_id,
            revision_id,
            model_id,
            &format!("dbt-materialization-{run_id}"),
        )
        .await
        .map_err(|error| internal_error_string(error.to_string()))?;
    if run.id != run_id {
        return Err((
            StatusCode::CONFLICT,
            format!(
                "a dbt materialization is already active for this workspace (run {})",
                run.id
            ),
        ));
    }
    if let Err(error) = state
        .temporal
        .start_dbt_materialization(
            crate::workflows::dbt_materialization::DbtMaterializationInput { run_id },
        )
        .await
    {
        let _ = state.dbt_materialization_repo.fail(run_id, &error).await;
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Unable to start dbt materialization: {error}"),
        ));
    }
    Ok((StatusCode::ACCEPTED, Json(run)))
}

async fn get_materialization(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, run_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DbtMaterializationRun>> {
    state
        .dbt_materialization_repo
        .find(workspace_id, run_id)
        .await
        .map_err(|error| internal_error_string(error.to_string()))?
        .map(Json)
        .ok_or((
            StatusCode::NOT_FOUND,
            "dbt materialization run not found".to_string(),
        ))
}

async fn cancel_materialization(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, run_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DbtMaterializationRun>> {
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
        .map(Json)
        .ok_or((
            StatusCode::NOT_FOUND,
            "dbt materialization run not found".to_string(),
        ))
}
