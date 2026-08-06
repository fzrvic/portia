mod raw;
mod lake;
mod dataset;

use std::sync::Arc;
use axum::{http::StatusCode, Json, Router};
use uuid::Uuid;

use crate::{
    models::DatasetReconciliationJob,
    routes::{bad, internal, ApiResult},
    services::repository,
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .merge(raw::router())
        .merge(lake::router())
        .merge(dataset::router())
}

pub fn valid_name(value: String) -> Result<String, crate::routes::ApiError> {
    repository::validate_repository_dataset_name(&value).map_err(bad)
}

pub async fn start_reconciliation(
    state: &AppState,
    workspace_id: Uuid,
    dataset_id: Uuid,
    operation: &str,
    name: Option<String>,
    description: Option<String>,
    table_ids: Vec<Uuid>,
) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> {
    if operation != "DELETE" && !table_ids.is_empty() {
        let exists = repository::verify_lake_tables_exist(&state.pool, workspace_id, &table_ids)
            .await
            .map_err(internal)?;
        if !exists {
            return Err((
                StatusCode::BAD_REQUEST,
                "Select valid lake tables".to_string(),
            ));
        }
    }
    let id = Uuid::new_v4();
    let workflow_id = format!("dataset-reconciliation-{id}");
    let job = crate::services::job::create_reconciliation_job(
        &state.pool,
        id,
        workspace_id,
        dataset_id,
        operation,
        name,
        description,
        table_ids,
        workflow_id.clone(),
    )
    .await
    .map_err(internal)?;

    if let Err(error) = state
        .temporal
        .start_dataset_reconciliation(
            crate::workflows::dataset_reconciliation::DatasetReconciliationInput {
                job_id: id,
                workspace_id,
            },
        )
        .await
    {
        crate::services::job::fail_reconciliation_job(&state.pool, id, &error.to_string())
            .await
            .map_err(internal)?;
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Unable to start dataset reconciliation: {error}"),
        ));
    }
    Ok((StatusCode::ACCEPTED, Json(job)))
}
