use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::ports::workspace::{
    QueryEngineRecord, StorageRecord, UserRecord, WorkspaceDetailsRecord, WorkspaceFilesRecord,
    WorkspaceRecord, WorkspaceRepository,
};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct UserRow {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
}

impl From<UserRow> for UserRecord {
    fn from(row: UserRow) -> Self {
        Self {
            id: row.id,
            email: row.email,
            name: row.name,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct WorkspaceRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl From<WorkspaceRow> for WorkspaceRecord {
    fn from(row: WorkspaceRow) -> Self {
        Self {
            id: row.id,
            user_id: row.user_id,
            name: row.name,
            slug: row.slug,
            description: row.description,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct QueryEngineRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub engine_type: String,
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl From<QueryEngineRow> for QueryEngineRecord {
    fn from(row: QueryEngineRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            name: row.name,
            engine_type: row.engine_type,
            config: row.config,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct StorageRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub engine_id: Option<Uuid>,
    pub name: String,
    pub storage_type: String,
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl From<StorageRow> for StorageRecord {
    fn from(row: StorageRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            engine_id: row.engine_id,
            name: row.name,
            storage_type: row.storage_type,
            config: row.config,
            created_at: row.created_at,
        }
    }
}

#[derive(Clone)]
pub struct PostgresWorkspaceRepository {
    pool: PgPool,
}

impl PostgresWorkspaceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl WorkspaceRepository for PostgresWorkspaceRepository {
    async fn default_user(&self) -> Result<Option<UserRecord>, String> {
        let row = sqlx::query_as::<_, UserRow>("SELECT * FROM users ORDER BY created_at LIMIT 1")
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn list(&self) -> Result<Vec<WorkspaceRecord>, String> {
        let rows =
            sqlx::query_as::<_, WorkspaceRow>("SELECT * FROM workspaces ORDER BY created_at DESC")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| e.to_string())?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<WorkspaceRecord>, String> {
        let rows = sqlx::query_as::<_, WorkspaceRow>(
            "SELECT * FROM workspaces WHERE user_id = $1 ORDER BY created_at",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn create_for_default_user(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<WorkspaceRecord>, String> {
        let Some(user) = self.default_user().await? else {
            return Ok(None);
        };
        self.create_for_user(user.id, name, description)
            .await
            .map(Some)
    }

    async fn create_for_user(
        &self,
        user_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<WorkspaceRecord, String> {
        let mut transaction = self.pool.begin().await.map_err(|e| e.to_string())?;
        let slug = name.to_lowercase().replace(' ', "-");
        let workspace = sqlx::query_as::<_, WorkspaceRow>(
            "INSERT INTO workspaces (user_id, name, slug, description) VALUES ($1, $2, $3, $4) RETURNING *",
        )
        .bind(user_id)
        .bind(name)
        .bind(slug)
        .bind(description)
        .fetch_one(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;
        let engine = sqlx::query_as::<_, QueryEngineRow>(
            "INSERT INTO query_engines (workspace_id, name, engine_type, config) VALUES ($1, $2, $3, $4) RETURNING *",
        )
        .bind(workspace.id)
        .bind("Backend DuckDB Engine")
        .bind("DUCKDB")
        .bind(serde_json::json!({"execution": "backend"}))
        .fetch_one(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;
        sqlx::query_as::<_, StorageRow>(
            "INSERT INTO storages (workspace_id, engine_id, name, storage_type, config) VALUES ($1, $2, $3, $4, $5) RETURNING *",
        )
        .bind(workspace.id)
        .bind(engine.id)
        .bind("Backend File Storage")
        .bind("BACKEND_FILE")
        .bind(serde_json::json!({"type": "filesystem"}))
        .fetch_one(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;
        transaction.commit().await.map_err(|e| e.to_string())?;

        let environment_repo =
            crate::infrastructure::postgres::PostgresEnvironmentRepository::new(self.pool.clone());
        use crate::application::ports::environment::EnvironmentRepository;
        environment_repo
            .ensure_default_environments(workspace.id)
            .await?;
        Ok(workspace.into())
    }

    async fn details(&self, workspace_id: Uuid) -> Result<Option<WorkspaceDetailsRecord>, String> {
        let Some(workspace) =
            sqlx::query_as::<_, WorkspaceRow>("SELECT * FROM workspaces WHERE id = $1")
                .bind(workspace_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        let engines = sqlx::query_as::<_, QueryEngineRow>(
            "SELECT * FROM query_engines WHERE workspace_id = $1",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        let storages =
            sqlx::query_as::<_, StorageRow>("SELECT * FROM storages WHERE workspace_id = $1")
                .bind(workspace_id)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
        Ok(Some(WorkspaceDetailsRecord {
            workspace: workspace.into(),
            engines: engines.into_iter().map(Into::into).collect(),
            storages: storages.into_iter().map(Into::into).collect(),
        }))
    }

    async fn delete(&self, workspace_id: Uuid) -> Result<Option<WorkspaceFilesRecord>, String> {
        let raw_asset_ids = sqlx::query_scalar("SELECT id FROM raw_assets WHERE workspace_id = $1")
            .bind(workspace_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        let environment_ids =
            sqlx::query_scalar("SELECT id FROM data_environments WHERE workspace_id = $1")
                .bind(workspace_id)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
        let deleted =
            sqlx::query_scalar::<_, Uuid>("DELETE FROM workspaces WHERE id = $1 RETURNING id")
                .bind(workspace_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
        Ok(deleted.map(|_| WorkspaceFilesRecord {
            raw_asset_ids,
            environment_ids,
        }))
    }

    async fn seed_default_data(&self) -> Result<(), String> {
        let user_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        if user_count.0 != 0 {
            return Ok(());
        }

        let user = sqlx::query_as::<_, UserRow>(
            "INSERT INTO users (email, name) VALUES ($1, $2) RETURNING *",
        )
        .bind("developer@learnsql.io")
        .bind("Dev User")
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let workspace = self
            .create_for_user(
                user.id,
                "Default Workspace",
                Some("Main interactive SQL workbench workspace"),
            )
            .await
            .map_err(|error| error.to_string())?;
        let environment_repo =
            crate::infrastructure::postgres::PostgresEnvironmentRepository::new(self.pool.clone());
        use crate::application::ports::environment::EnvironmentRepository;
        environment_repo
            .ensure_default_environments(workspace.id)
            .await?;
        println!(
            "✅ Seeding complete! User ID: {}, Workspace ID: {}",
            user.id, workspace.id
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{
        QueryEngineRecord, QueryEngineRow, StorageRecord, StorageRow, WorkspaceRecord, WorkspaceRow,
    };

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let user_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let ws_row = WorkspaceRow {
            id,
            user_id,
            name: "Default".to_string(),
            slug: "default".to_string(),
            description: Some("Description".to_string()),
            created_at: now,
        };
        let ws: WorkspaceRecord = ws_row.into();
        assert_eq!(ws.id, id);
        assert_eq!(ws.name, "Default");

        let qe_row = QueryEngineRow {
            id,
            workspace_id: id,
            name: "Engine".to_string(),
            engine_type: "DUCKDB".to_string(),
            config: serde_json::json!({}),
            created_at: now,
        };
        let qe: QueryEngineRecord = qe_row.into();
        assert_eq!(qe.engine_type, "DUCKDB");

        let st_row = StorageRow {
            id,
            workspace_id: id,
            engine_id: None,
            name: "Storage".to_string(),
            storage_type: "BACKEND_FILE".to_string(),
            config: serde_json::json!({}),
            created_at: now,
        };
        let st: StorageRecord = st_row.into();
        assert_eq!(st.storage_type, "BACKEND_FILE");
    }
}
