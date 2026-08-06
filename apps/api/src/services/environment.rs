use sqlx::PgPool;
use uuid::Uuid;

use crate::models::{CreateEnvironmentReq, DataEnvironment, Dataset};

pub struct LoadedDataset {
    pub dataset_id: String,
    pub db_path: String,
}

pub async fn list(pool: &PgPool, workspace_id: Uuid) -> Result<Vec<DataEnvironment>, sqlx::Error> {
    sqlx::query_as::<_, DataEnvironment>(
        "SELECT * FROM data_environments WHERE workspace_id = $1 ORDER BY created_at ASC",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await
}

pub async fn find(
    pool: &PgPool,
    workspace_id: Uuid,
    environment_id: Uuid,
) -> Result<Option<DataEnvironment>, sqlx::Error> {
    sqlx::query_as::<_, DataEnvironment>(
        "SELECT * FROM data_environments WHERE id = $1 AND workspace_id = $2",
    )
    .bind(environment_id)
    .bind(workspace_id)
    .fetch_optional(pool)
    .await
}

pub async fn create(
    pool: &PgPool,
    workspace_id: Uuid,
    payload: CreateEnvironmentReq,
) -> Result<DataEnvironment, String> {
    let engine_type = match payload.provider_type.as_str() {
        "DUCKDB" => "DUCKDB_FILE",
        "SQLITE" => "SQLITE_FILE",
        _ => return Err("Unsupported environment provider".to_string()),
    };
    let config = payload.config.unwrap_or_else(|| serde_json::json!({}));
    if !config.is_object() {
        return Err("Environment config must be a JSON object".to_string());
    }
    let environment = sqlx::query_as::<_, DataEnvironment>(
        "INSERT INTO data_environments (workspace_id, name, provider_type, engine_type, storage_type, config) VALUES ($1, $2, $3, $4, 'BACKEND_FILE', $5) RETURNING *",
    )
    .bind(workspace_id)
    .bind(payload.name)
    .bind(payload.provider_type)
    .bind(engine_type)
    .bind(config)
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())?;
    let provider = environment.provider_type.clone();
    let id = environment.id;
    let db_path = tokio::task::spawn_blocking(move || crate::services::repository::provision_empty_environment(id, &provider))
        .await.map_err(|e| e.to_string())??;
    let mut config = environment.config.clone();
    config["db_path"] = serde_json::json!(db_path);
    sqlx::query("UPDATE data_environments SET config=$1 WHERE id=$2").bind(&config).bind(environment.id).execute(pool).await.map_err(|e| e.to_string())?;
    Ok(DataEnvironment { config, ..environment })
}

pub async fn provision_stable_databases(pool: &PgPool) -> Result<(), String> {
    let environments = sqlx::query_as::<_, DataEnvironment>("SELECT * FROM data_environments").fetch_all(pool).await.map_err(|e| e.to_string())?;
    for environment in environments { let provider=environment.provider_type.clone(); let id=environment.id; let path=tokio::task::spawn_blocking(move || crate::services::repository::provision_empty_environment(id,&provider)).await.map_err(|e| e.to_string())??; let mut config=environment.config; config["db_path"]=serde_json::json!(path); sqlx::query("UPDATE data_environments SET config=$1 WHERE id=$2").bind(config).bind(id).execute(pool).await.map_err(|e| e.to_string())?; }
    Ok(())
}

pub async fn load_dataset(
    pool: &PgPool,
    environment: DataEnvironment,
    dataset_id: String,
) -> Result<LoadedDataset, String> {
    let env_uuid = environment
        .config
        .get("env_uuid")
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| environment.id.to_string());
    let db_path = crate::services::data_loader::provision(
        environment.provider_type,
        env_uuid,
        dataset_id.clone(),
    )
    .await?;
    let mut config = environment.config;
    config["db_path"] = serde_json::json!(db_path);
    config["active_dataset_id"] = serde_json::json!(dataset_id);
    sqlx::query("UPDATE data_environments SET config = $1 WHERE id = $2")
        .bind(config)
        .bind(environment.id)
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LoadedDataset {
        dataset_id,
        db_path,
    })
}

pub async fn load_managed_dataset(
    pool: &PgPool,
    environment: DataEnvironment,
    dataset: &Dataset,
    source_path: std::path::PathBuf,
) -> Result<LoadedDataset, String> {
    let env_uuid = environment
        .config
        .get("env_uuid")
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| environment.id.to_string());
    let dataset_id = dataset.id.to_string();
    let db_path = crate::services::data_loader::provision_from_path(
        environment.provider_type,
        env_uuid,
        dataset_id.clone(),
        source_path,
    )
    .await?;
    let mut config = environment.config;
    config["db_path"] = serde_json::json!(db_path);
    config["active_dataset_id"] = serde_json::json!(dataset_id.clone());
    config["active_dataset_name"] = serde_json::json!(dataset.name);
    sqlx::query("UPDATE data_environments SET config = $1 WHERE id = $2")
        .bind(config)
        .bind(environment.id)
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(LoadedDataset {
        dataset_id,
        db_path,
    })
}

pub async fn ensure_default_environments(pool: &PgPool, workspace_id: Uuid) -> Result<(), String> {
    for (provider_type, name) in [
        ("DUCKDB", "DuckDB Engine Environment"),
        ("SQLITE", "SQLite Engine Environment"),
    ] {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM data_environments WHERE workspace_id = $1 AND provider_type = $2 AND storage_type = 'BACKEND_FILE')",
        )
        .bind(workspace_id)
        .bind(provider_type)
        .fetch_one(pool)
        .await
        .map_err(|error| error.to_string())?;
        if !exists {
            create(
                pool,
                workspace_id,
                CreateEnvironmentReq {
                    name: name.to_string(),
                    provider_type: provider_type.to_string(),
                    config: Some(serde_json::json!({})),
                },
            )
            .await?;
        }
    }
    Ok(())
}

pub async fn reconcile_legacy_environments(pool: &PgPool) -> Result<u64, String> {
    let workspace_ids = sqlx::query_scalar::<_, Uuid>(
        "SELECT DISTINCT workspace_id FROM data_environments WHERE provider_type = 'LOCAL' OR engine_type = 'DUCKDB_WASM' OR storage_type = 'LOCAL_VFS'",
    )
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;
    let mut removed = 0;
    for workspace_id in workspace_ids {
        ensure_default_environments(pool, workspace_id).await?;
        removed += sqlx::query(
            "DELETE FROM data_environments WHERE workspace_id = $1 AND (provider_type = 'LOCAL' OR engine_type = 'DUCKDB_WASM' OR storage_type = 'LOCAL_VFS')",
        )
        .bind(workspace_id)
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?
        .rows_affected();
    }
    Ok(removed)
}
