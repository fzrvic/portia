use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::models::{Dataset, QueryEngine, Storage, User, Workspace};

#[derive(Serialize)]
pub struct WorkspaceDetails {
    pub workspace: Workspace,
    pub engines: Vec<QueryEngine>,
    pub storages: Vec<Storage>,
    pub datasets: Vec<Dataset>,
}

pub struct WorkspaceFiles {
    pub raw_asset_ids: Vec<Uuid>,
    pub environment_ids: Vec<Uuid>,
}

pub async fn default_user(pool: &PgPool) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as::<_, User>("SELECT * FROM users ORDER BY created_at LIMIT 1")
        .fetch_optional(pool)
        .await
}

pub async fn list(pool: &PgPool) -> Result<Vec<Workspace>, sqlx::Error> {
    sqlx::query_as::<_, Workspace>("SELECT * FROM workspaces ORDER BY created_at DESC")
        .fetch_all(pool)
        .await
}

pub async fn list_for_user(pool: &PgPool, user_id: Uuid) -> Result<Vec<Workspace>, sqlx::Error> {
    sqlx::query_as::<_, Workspace>(
        "SELECT * FROM workspaces WHERE user_id = $1 ORDER BY created_at",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

pub async fn create_for_default_user(
    pool: &PgPool,
    name: &str,
    description: Option<&str>,
) -> Result<Option<Workspace>, sqlx::Error> {
    let Some(user) = default_user(pool).await? else {
        return Ok(None);
    };
    create_for_user(pool, user.id, name, description)
        .await
        .map(Some)
}

pub async fn create_for_user(
    pool: &PgPool,
    user_id: Uuid,
    name: &str,
    description: Option<&str>,
) -> Result<Workspace, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    let slug = name.to_lowercase().replace(' ', "-");
    let workspace = sqlx::query_as::<_, Workspace>(
        "INSERT INTO workspaces (user_id, name, slug, description) VALUES ($1, $2, $3, $4) RETURNING *",
    )
    .bind(user_id)
    .bind(name)
    .bind(slug)
    .bind(description)
    .fetch_one(&mut *transaction)
    .await?;
    let engine = sqlx::query_as::<_, QueryEngine>(
        "INSERT INTO query_engines (workspace_id, name, engine_type, config) VALUES ($1, $2, $3, $4) RETURNING *",
    )
    .bind(workspace.id)
    .bind("Backend DuckDB Engine")
    .bind("DUCKDB")
    .bind(serde_json::json!({"execution": "backend"}))
    .fetch_one(&mut *transaction)
    .await?;
    sqlx::query_as::<_, Storage>(
        "INSERT INTO storages (workspace_id, engine_id, name, storage_type, config) VALUES ($1, $2, $3, $4, $5) RETURNING *",
    )
    .bind(workspace.id)
    .bind(engine.id)
    .bind("Backend File Storage")
    .bind("BACKEND_FILE")
    .bind(serde_json::json!({"type": "filesystem"}))
    .fetch_one(&mut *transaction)
    .await?;
    transaction.commit().await?;
    crate::services::environment::ensure_default_environments(pool, workspace.id)
        .await
        .map_err(|e| sqlx::Error::Protocol(e))?;
    Ok(workspace)
}

pub async fn details(
    pool: &PgPool,
    workspace_id: Uuid,
) -> Result<Option<WorkspaceDetails>, sqlx::Error> {
    let Some(workspace) = sqlx::query_as::<_, Workspace>("SELECT * FROM workspaces WHERE id = $1")
        .bind(workspace_id)
        .fetch_optional(pool)
        .await?
    else {
        return Ok(None);
    };
    let engines =
        sqlx::query_as::<_, QueryEngine>("SELECT * FROM query_engines WHERE workspace_id = $1")
            .bind(workspace_id)
            .fetch_all(pool)
            .await?;
    let storages = sqlx::query_as::<_, Storage>("SELECT * FROM storages WHERE workspace_id = $1")
        .bind(workspace_id)
        .fetch_all(pool)
        .await?;
    let datasets = sqlx::query_as::<_, Dataset>(
        "SELECT * FROM datasets WHERE workspace_id = $1 ORDER BY created_at DESC",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(WorkspaceDetails {
        workspace,
        engines,
        storages,
        datasets,
    }))
}

pub async fn delete(
    pool: &PgPool,
    workspace_id: Uuid,
) -> Result<Option<WorkspaceFiles>, sqlx::Error> {
    let raw_asset_ids = sqlx::query_scalar("SELECT id FROM raw_assets WHERE workspace_id = $1")
        .bind(workspace_id)
        .fetch_all(pool)
        .await?;
    let environment_ids =
        sqlx::query_scalar("SELECT id FROM data_environments WHERE workspace_id = $1")
            .bind(workspace_id)
            .fetch_all(pool)
            .await?;
    let deleted =
        sqlx::query_scalar::<_, Uuid>("DELETE FROM workspaces WHERE id = $1 RETURNING id")
            .bind(workspace_id)
            .fetch_optional(pool)
            .await?;
    Ok(deleted.map(|_| WorkspaceFiles {
        raw_asset_ids,
        environment_ids,
    }))
}

pub async fn seed_default_data(pool: &PgPool) -> Result<(), String> {
    let user_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await
        .map_err(|error| error.to_string())?;
    if user_count.0 != 0 {
        return Ok(());
    }

    let user =
        sqlx::query_as::<_, User>("INSERT INTO users (email, name) VALUES ($1, $2) RETURNING *")
            .bind("developer@learnsql.io")
            .bind("Dev User")
            .fetch_one(pool)
            .await
            .map_err(|error| error.to_string())?;
    let workspace = create_for_user(
        pool,
        user.id,
        "Default Workspace",
        Some("Main interactive SQL workbench workspace"),
    )
    .await
    .map_err(|error| error.to_string())?;
    crate::services::environment::ensure_default_environments(pool, workspace.id).await?;
    println!(
        "✅ Seeding complete! User ID: {}, Workspace ID: {}",
        user.id, workspace.id
    );
    Ok(())
}
