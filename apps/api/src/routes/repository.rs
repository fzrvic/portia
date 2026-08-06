use std::sync::Arc;

use axum::{
    extract::{Multipart, Path, State},
    http::StatusCode,
    Json,
};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use super::ApiResult;
use crate::{
    models::{
        CreateLakeImportReq, CreateRepositoryDatasetReq, UpdateRepositoryDatasetReq, DatasetReconciliationJob, RepositoryDataset, CreateWarehouseDatasetReq, LakeImportJob, LakeTable, RawAsset,
        RawFile, WarehouseDataset, WarehouseLoad, WarehouseLoadJob,
    },
    services::{environment, repository},
    AppState,
};

pub async fn list_raw(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<RawAsset>>> {
    repository::list_assets(&state.pool, workspace_id)
        .await
        .map(Json)
        .map_err(internal)
}

pub async fn raw_files(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, asset_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<RawFile>>> {
    ensure_asset(&state, workspace_id, asset_id).await?;
    repository::list_files(&state.pool, asset_id)
        .await
        .map(Json)
        .map_err(internal)
}

pub async fn upload_raw(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    mut multipart: Multipart,
) -> ApiResult<Json<RawAsset>> {
    let asset_id = Uuid::new_v4();
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;
    let mut uploaded: Option<(String, std::path::PathBuf)> = None;
    while let Some(field) = multipart.next_field().await.map_err(bad)? {
        match field.name() {
            Some("name") => name = Some(field.text().await.map_err(bad)?),
            Some("description") => description = Some(field.text().await.map_err(bad)?),
            Some("file") if uploaded.is_none() => {
                let file_name = field
                    .file_name()
                    .ok_or_else(|| {
                        (
                            StatusCode::BAD_REQUEST,
                            "Raw upload needs a file name".to_string(),
                        )
                    })?
                    .to_string();
                repository::safe_name(&file_name).map_err(service)?;
                let target = repository::original_path(asset_id, &file_name).map_err(service)?;
                let parent = target.parent().unwrap();
                tokio::fs::create_dir_all(parent).await.map_err(io)?;
                let temporary = target.with_extension("upload");
                let mut output = tokio::fs::File::create(&temporary).await.map_err(io)?;
                let mut size = 0usize;
                let mut field = field;
                while let Some(chunk) = field.chunk().await.map_err(bad)? {
                    size += chunk.len();
                    if size > repository::MAX_UPLOAD_BYTES {
                        let _ = tokio::fs::remove_file(&temporary).await;
                        return Err((
                            StatusCode::BAD_REQUEST,
                            "Raw upload exceeds 1 GiB".to_string(),
                        ));
                    }
                    output.write_all(&chunk).await.map_err(io)?;
                }
                output.flush().await.map_err(io)?;
                tokio::fs::rename(&temporary, &target).await.map_err(io)?;
                uploaded = Some((file_name, target));
            }
            _ => {}
        }
    }
    let (file_name, original) = uploaded.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "Choose a raw data file or ZIP archive".to_string(),
        )
    })?;
    let display_name = valid_name(name.unwrap_or_else(|| file_name.clone()))?;
    let asset_dir = repository::raw_dir(asset_id);
    let original_path = original.to_string_lossy().to_string();
    let outcome =
        tokio::task::spawn_blocking(move || repository::unpack_or_copy(asset_id, &original))
            .await
            .map_err(|e| service(e.to_string()))?;
    if let Err(error) = outcome {
        let _ = tokio::fs::remove_dir_all(&asset_dir).await;
        return Err(service(error));
    }
    let asset = sqlx::query_as::<_, RawAsset>("INSERT INTO raw_assets (id, workspace_id, name, description, source_type, original_path, metadata) VALUES ($1, $2, $3, $4, 'UPLOAD', $5, '{}'::jsonb) RETURNING *")
        .bind(asset_id).bind(workspace_id).bind(display_name).bind(description.filter(|s| !s.trim().is_empty())).bind(&original_path).fetch_one(&state.pool).await.map_err(internal)?;
    let files = tokio::task::spawn_blocking(move || repository::discover_raw_files(asset_id))
        .await
        .map_err(|e| service(e.to_string()))?
        .map_err(service)?;
    for (relative_path, format, size_bytes) in files {
        sqlx::query("INSERT INTO raw_files (raw_asset_id, relative_path, format, size_bytes) VALUES ($1, $2, $3, $4)").bind(asset_id).bind(relative_path).bind(format).bind(size_bytes).execute(&state.pool).await.map_err(internal)?;
    }
    Ok(Json(asset))
}

pub async fn delete_raw(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, asset_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    ensure_asset(&state, workspace_id, asset_id).await?;
    let lake_references: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM lake_tables lt JOIN raw_files rf ON rf.id = lt.raw_file_id WHERE rf.raw_asset_id = $1").bind(asset_id).fetch_one(&state.pool).await.map_err(internal)?;
    if lake_references > 0 {
        return Err((
            StatusCode::CONFLICT,
            "Raw asset is used by lake tables; delete those tables first".to_string(),
        ));
    }
    sqlx::query("DELETE FROM raw_assets WHERE id = $1")
        .bind(asset_id)
        .execute(&state.pool)
        .await
        .map_err(internal)?;
    tokio::fs::remove_dir_all(repository::raw_dir(asset_id))
        .await
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                (StatusCode::NO_CONTENT, String::new())
            } else {
                io(e)
            }
        })?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_lake(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<LakeTable>>> {
    repository::list_lake_tables(&state.pool, workspace_id)
        .await
        .map(Json)
        .map_err(internal)
}

pub async fn import_lake(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateLakeImportReq>,
) -> ApiResult<(StatusCode, Json<LakeImportJob>)> {
    if payload.raw_file_ids.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Select at least one raw file".to_string(),
        ));
    }
    let files = sqlx::query_as::<_, RawFile>("SELECT rf.* FROM raw_files rf JOIN raw_assets ra ON ra.id = rf.raw_asset_id WHERE ra.workspace_id = $1 AND rf.id = ANY($2)").bind(workspace_id).bind(&payload.raw_file_ids).fetch_all(&state.pool).await.map_err(internal)?;
    if files.len() != payload.raw_file_ids.len() {
        return Err((
            StatusCode::NOT_FOUND,
            "A selected raw file was not found".to_string(),
        ));
    }
    let mut table_names = std::collections::HashMap::new();
    for file in files {
        let default_name = std::path::Path::new(&file.relative_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("table")
            .to_string();
        let requested_name = valid_name(
            payload
                .table_names
                .get(&file.id)
                .cloned()
                .unwrap_or(default_name),
        )?;
        table_names.insert(file.id, requested_name);
    }
    let job_id = Uuid::new_v4();
    let workflow_id = format!("lake-import-{job_id}");
    let job = sqlx::query_as::<_, LakeImportJob>("INSERT INTO lake_import_jobs (id,workspace_id,workflow_id,raw_file_ids,table_names) VALUES ($1,$2,$3,$4,$5) RETURNING *")
        .bind(job_id).bind(workspace_id).bind(&workflow_id)
        .bind(serde_json::to_value(&payload.raw_file_ids).map_err(|e| service(e.to_string()))?)
        .bind(serde_json::to_value(table_names).map_err(|e| service(e.to_string()))?)
        .fetch_one(&state.pool).await.map_err(internal)?;
    let input = crate::workflows::lake_ingestion::LakeIngestionInput {
        job_id,
        workspace_id,
    };
    if let Err(error) = state.temporal.start_lake_ingestion(input).await {
        sqlx::query("UPDATE lake_import_jobs SET status='FAILED',error_message=$2,completed_at=NOW() WHERE id=$1")
            .bind(job_id).bind(&error).execute(&state.pool).await.map_err(internal)?;
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Unable to start lake import: {error}"),
        ));
    }
    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub async fn get_lake_import(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, job_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<LakeImportJob>> {
    sqlx::query_as::<_, LakeImportJob>(
        "SELECT * FROM lake_import_jobs WHERE id=$1 AND workspace_id=$2",
    )
    .bind(job_id)
    .bind(workspace_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(internal)?
    .map(Json)
    .ok_or((
        StatusCode::NOT_FOUND,
        "Lake import job not found".to_string(),
    ))
}

pub async fn delete_lake(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, table_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let table = find_lake(&state, workspace_id, table_id).await?;
    let referenced: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM repository_dataset_tables dt JOIN repository_datasets d ON d.id=dt.dataset_id WHERE d.workspace_id=$1 AND dt.lake_table_id=$2)").bind(workspace_id).bind(table_id).fetch_one(&state.pool).await.map_err(internal)?;
    if referenced {
        return Err((
            StatusCode::CONFLICT,
            "Lake table is used by a repository dataset".to_string(),
        ));
    }
    let path_name = table.name.clone();
    tokio::task::spawn_blocking(move || {
        let connection = duckdb::Connection::open_in_memory().map_err(|e| e.to_string())?;
        repository::attach_lake(&connection, workspace_id)?;
        connection
            .execute_batch(&format!(
                "DROP TABLE lake.main.\"{}\"",
                path_name.replace('"', "\"\"")
            ))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| service(e.to_string()))?
    .map_err(service)?;
    sqlx::query("DELETE FROM lake_tables WHERE id = $1")
        .bind(table_id)
        .execute(&state.pool)
        .await
        .map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_repository_datasets(State(state): State<Arc<AppState>>, Path(workspace_id): Path<Uuid>) -> ApiResult<Json<Vec<RepositoryDataset>>> { repository::list_repository_datasets(&state.pool, workspace_id).await.map(Json).map_err(internal) }
async fn start_reconciliation(state: &AppState, workspace_id: Uuid, dataset_id: Uuid, operation: &str, name: Option<String>, description: Option<String>, table_ids: Vec<Uuid>) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> { if operation != "DELETE" && table_ids.is_empty() { return Err((StatusCode::BAD_REQUEST, "Select at least one lake table".to_string())); } if operation != "DELETE" { let found:i64=sqlx::query_scalar("SELECT COUNT(*) FROM lake_tables WHERE workspace_id=$1 AND id=ANY($2)").bind(workspace_id).bind(&table_ids).fetch_one(&state.pool).await.map_err(internal)?; if found!=table_ids.len() as i64{return Err((StatusCode::BAD_REQUEST,"Select valid lake tables".to_string()));} } let id=Uuid::new_v4(); let workflow_id=format!("dataset-reconciliation-{id}"); let job=sqlx::query_as::<_,DatasetReconciliationJob>("INSERT INTO dataset_reconciliation_jobs(id,workspace_id,dataset_id,operation,requested_name,requested_description,requested_table_ids,workflow_id) VALUES($1,$2,$3,$4,$5,$6,$7,$8) RETURNING *").bind(id).bind(workspace_id).bind(dataset_id).bind(operation).bind(name).bind(description).bind(serde_json::to_value(table_ids).unwrap()).bind(&workflow_id).fetch_one(&state.pool).await.map_err(internal)?; if let Err(error)=state.temporal.start_dataset_reconciliation(crate::workflows::dataset_reconciliation::DatasetReconciliationInput { job_id:id, workspace_id }).await { sqlx::query("UPDATE dataset_reconciliation_jobs SET status='FAILED',error_message=$2,completed_at=NOW() WHERE id=$1").bind(id).bind(&error).execute(&state.pool).await.map_err(internal)?; return Err((StatusCode::SERVICE_UNAVAILABLE,format!("Unable to start dataset reconciliation: {error}"))); } Ok((StatusCode::ACCEPTED,Json(job))) }
pub async fn create_repository_dataset(State(state): State<Arc<AppState>>, Path(workspace_id): Path<Uuid>, Json(payload): Json<CreateRepositoryDatasetReq>) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> { let name=valid_name(payload.name)?; let exists:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM repository_datasets WHERE workspace_id=$1 AND name=$2)").bind(workspace_id).bind(&name).fetch_one(&state.pool).await.map_err(internal)?; if exists{return Err((StatusCode::CONFLICT,"Dataset name already exists".to_string()));} start_reconciliation(&state,workspace_id,Uuid::new_v4(),"CREATE",Some(name),payload.description.filter(|v|!v.trim().is_empty()),payload.lake_table_ids).await }
pub async fn update_repository_dataset(State(state): State<Arc<AppState>>, Path((workspace_id,dataset_id)): Path<(Uuid,Uuid)>, Json(payload): Json<UpdateRepositoryDatasetReq>) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> { let dataset:RepositoryDataset=sqlx::query_as("SELECT d.id,d.workspace_id,d.name,d.description,COALESCE(array_agg(dt.lake_table_id) FILTER (WHERE dt.lake_table_id IS NOT NULL),ARRAY[]::uuid[]) table_ids,d.created_at FROM repository_datasets d LEFT JOIN repository_dataset_tables dt ON dt.dataset_id=d.id WHERE d.id=$1 AND d.workspace_id=$2 GROUP BY d.id").bind(dataset_id).bind(workspace_id).fetch_optional(&state.pool).await.map_err(internal)?.ok_or((StatusCode::NOT_FOUND,"Repository dataset not found".to_string()))?; start_reconciliation(&state,workspace_id,dataset_id,"UPDATE",Some(dataset.name),payload.description.filter(|v|!v.trim().is_empty()),payload.lake_table_ids).await }
pub async fn delete_repository_dataset(State(state): State<Arc<AppState>>, Path((workspace_id,dataset_id)): Path<(Uuid,Uuid)>) -> ApiResult<(StatusCode, Json<DatasetReconciliationJob>)> { let exists:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM repository_datasets WHERE id=$1 AND workspace_id=$2)").bind(dataset_id).bind(workspace_id).fetch_one(&state.pool).await.map_err(internal)?; if !exists{return Err((StatusCode::NOT_FOUND,"Repository dataset not found".to_string()));} start_reconciliation(&state,workspace_id,dataset_id,"DELETE",None,None,vec![]).await }
pub async fn get_dataset_reconciliation_job(State(state): State<Arc<AppState>>, Path((workspace_id,job_id)): Path<(Uuid,Uuid)>) -> ApiResult<Json<DatasetReconciliationJob>> { sqlx::query_as("SELECT * FROM dataset_reconciliation_jobs WHERE id=$1 AND workspace_id=$2").bind(job_id).bind(workspace_id).fetch_optional(&state.pool).await.map_err(internal)?.map(Json).ok_or((StatusCode::NOT_FOUND,"Dataset reconciliation job not found".to_string())) }

pub async fn list_warehouse_datasets(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<WarehouseDataset>>> {
    repository::list_warehouse_datasets(&state.pool, workspace_id)
        .await
        .map(Json)
        .map_err(internal)
}

pub async fn create_warehouse_dataset(
    State(state): State<Arc<AppState>>,
    Path(workspace_id): Path<Uuid>,
    Json(payload): Json<CreateWarehouseDatasetReq>,
) -> ApiResult<Json<WarehouseDataset>> {
    let tables = sqlx::query_as::<_, LakeTable>(
        "SELECT * FROM lake_tables WHERE workspace_id = $1 AND id = ANY($2) ORDER BY name",
    )
    .bind(workspace_id)
    .bind(&payload.lake_table_ids)
    .fetch_all(&state.pool)
    .await
    .map_err(internal)?;
    if tables.len() != payload.lake_table_ids.len() || tables.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Select valid lake tables".to_string(),
        ));
    }
    let dataset = sqlx::query_as::<_, WarehouseDataset>("INSERT INTO warehouse_datasets (id, workspace_id, name, description, table_ids) VALUES ($1, $2, $3, $4, $5) RETURNING *")
        .bind(Uuid::new_v4()).bind(workspace_id).bind(valid_name(payload.name)?).bind(payload.description.filter(|value| !value.trim().is_empty())).bind(serde_json::to_value(payload.lake_table_ids).unwrap()).fetch_one(&state.pool).await.map_err(|error| if is_unique(&error) { (StatusCode::CONFLICT, "Warehouse dataset name already exists".to_string()) } else { internal(error) })?;
    Ok(Json(dataset))
}

pub async fn delete_warehouse_dataset(
    State(state): State<Arc<AppState>>,
    Path((workspace_id, dataset_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let dataset = find_warehouse_dataset(&state, workspace_id, dataset_id).await?;
    let loads = sqlx::query_as::<_, WarehouseLoad>("SELECT wl.* FROM warehouse_loads wl JOIN warehouse_datasets wd ON wd.id = wl.warehouse_dataset_id WHERE wd.id = $1").bind(dataset.id).fetch_all(&state.pool).await.map_err(internal)?;
    sqlx::query("UPDATE data_environments SET config = config - 'db_path' - 'active_warehouse_id' - 'active_warehouse_dataset_id' - 'active_warehouse_load_id' - 'active_warehouse_name' WHERE id = ANY($1) AND config->>'active_warehouse_dataset_id' = $2")
        .bind(loads.iter().map(|load| load.environment_id).collect::<Vec<_>>())
        .bind(dataset.id.to_string())
        .execute(&state.pool).await.map_err(internal)?;
    sqlx::query("DELETE FROM warehouse_datasets WHERE id = $1")
        .bind(dataset.id)
        .execute(&state.pool)
        .await
        .map_err(internal)?;
    for load in loads {
        let _ = tokio::fs::remove_file(load.file_path).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn ensure_asset(state: &AppState, workspace_id: Uuid, asset_id: Uuid) -> ApiResult<RawAsset> {
    sqlx::query_as("SELECT * FROM raw_assets WHERE id = $1 AND workspace_id = $2")
        .bind(asset_id)
        .bind(workspace_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "Raw asset not found".to_string()))
}
async fn find_lake(state: &AppState, workspace_id: Uuid, table_id: Uuid) -> ApiResult<LakeTable> {
    sqlx::query_as("SELECT * FROM lake_tables WHERE id = $1 AND workspace_id = $2")
        .bind(table_id)
        .bind(workspace_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "Lake table not found".to_string()))
}
async fn find_warehouse_dataset(
    state: &AppState,
    workspace_id: Uuid,
    dataset_id: Uuid,
) -> ApiResult<WarehouseDataset> {
    sqlx::query_as("SELECT * FROM warehouse_datasets WHERE id = $1 AND workspace_id = $2")
        .bind(dataset_id)
        .bind(workspace_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal)?
        .ok_or((
            StatusCode::NOT_FOUND,
            "Warehouse dataset not found".to_string(),
        ))
}
fn valid_name(value: String) -> Result<String, (StatusCode, String)> {
    let value = value.trim().to_string();
    (!value.is_empty() && value.len() <= 255)
        .then_some(value)
        .ok_or((
            StatusCode::BAD_REQUEST,
            "Name is required and must be 255 characters or shorter".to_string(),
        ))
}
fn bad(error: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, error.to_string())
}
fn io(error: std::io::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}
fn service(error: String) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, error)
}
fn internal(error: sqlx::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}
fn is_unique(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|e| e.code())
        .is_some_and(|c| c == "23505")
}
