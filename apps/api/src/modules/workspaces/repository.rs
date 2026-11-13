use sqlx::PgPool;
use uuid::Uuid;

use super::model::{
    QueryEngine, StorageLocation, User, Workspace, WorkspaceDeletionInventory, WorkspaceDetails,
};

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait WorkspaceRepository: Send + Sync {
    async fn default_user(&self) -> Result<Option<User>, String>;
    async fn create_user(&self, email: &str, name: &str) -> Result<User, String>;
    async fn list(&self) -> Result<Vec<Workspace>, String>;
    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Workspace>, String>;
    async fn create_workspace(
        &self,
        user_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<Workspace, String>;
    async fn create_query_engine(
        &self,
        workspace_id: Uuid,
        name: &str,
        engine_type: &str,
        config: serde_json::Value,
    ) -> Result<QueryEngine, String>;
    async fn create_storage(
        &self,
        workspace_id: Uuid,
        engine_id: Option<Uuid>,
        name: &str,
        storage_type: &str,
        config: serde_json::Value,
    ) -> Result<StorageLocation, String>;
    async fn details(&self, workspace_id: Uuid) -> Result<Option<WorkspaceDetails>, String>;
    async fn delete(&self, workspace_id: Uuid) -> Result<Option<WorkspaceDeletionInventory>, String>;
}

#[async_trait::async_trait]
pub trait WorkspaceStorageCleaner: Send + Sync {
    async fn cleanup_workspace_storage(
        &self,
        workspace_id: Uuid,
        files: &WorkspaceDeletionInventory,
    ) -> Result<(), String>;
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
    async fn default_user(&self) -> Result<Option<User>, String> {
        sqlx::query_as::<_, User>("SELECT * FROM users ORDER BY created_at LIMIT 1")
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    async fn list(&self) -> Result<Vec<Workspace>, String> {
        sqlx::query_as::<_, Workspace>("SELECT * FROM workspaces ORDER BY created_at DESC")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<Workspace>, String> {
        sqlx::query_as::<_, Workspace>(
            "SELECT * FROM workspaces WHERE user_id = $1 ORDER BY created_at",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn create_user(&self, email: &str, name: &str) -> Result<User, String> {
        sqlx::query_as::<_, User>("INSERT INTO users (email, name) VALUES ($1, $2) RETURNING *")
            .bind(email)
            .bind(name)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    async fn create_workspace(
        &self,
        user_id: Uuid,
        name: &str,
        description: Option<&str>,
    ) -> Result<Workspace, String> {
        let slug = name.to_lowercase().replace(' ', "-");
        sqlx::query_as::<_, Workspace>(
            "INSERT INTO workspaces (user_id, name, slug, description) VALUES ($1, $2, $3, $4) RETURNING *",
        )
        .bind(user_id)
        .bind(name)
        .bind(slug)
        .bind(description)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn create_query_engine(
        &self,
        workspace_id: Uuid,
        name: &str,
        engine_type: &str,
        config: serde_json::Value,
    ) -> Result<QueryEngine, String> {
        sqlx::query_as::<_, QueryEngine>(
            "INSERT INTO query_engines (workspace_id, name, engine_type, config) VALUES ($1, $2, $3, $4) RETURNING *",
        )
        .bind(workspace_id)
        .bind(name)
        .bind(engine_type)
        .bind(config)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn create_storage(
        &self,
        workspace_id: Uuid,
        engine_id: Option<Uuid>,
        name: &str,
        storage_type: &str,
        config: serde_json::Value,
    ) -> Result<StorageLocation, String> {
        sqlx::query_as::<_, StorageLocation>(
            "INSERT INTO storages (workspace_id, engine_id, name, storage_type, config) VALUES ($1, $2, $3, $4, $5) RETURNING *",
        )
        .bind(workspace_id)
        .bind(engine_id)
        .bind(name)
        .bind(storage_type)
        .bind(config)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn details(&self, workspace_id: Uuid) -> Result<Option<WorkspaceDetails>, String> {
        let Some(workspace) =
            sqlx::query_as::<_, Workspace>("SELECT * FROM workspaces WHERE id = $1")
                .bind(workspace_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        let engines =
            sqlx::query_as::<_, QueryEngine>("SELECT * FROM query_engines WHERE workspace_id = $1")
                .bind(workspace_id)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
        let storages =
            sqlx::query_as::<_, StorageLocation>("SELECT * FROM storages WHERE workspace_id = $1")
                .bind(workspace_id)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
        Ok(Some(WorkspaceDetails {
            workspace,
            engines,
            storages,
        }))
    }

    async fn delete(&self, workspace_id: Uuid) -> Result<Option<WorkspaceDeletionInventory>, String> {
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
        Ok(deleted.map(|_| WorkspaceDeletionInventory {
            raw_asset_ids,
            environment_ids,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{WorkspaceRepository, WorkspaceStorageCleaner};

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_workspace_repo(_: Option<&dyn WorkspaceRepository>) {}
        accepts_workspace_repo(None);
    }

    #[test]
    fn storage_cleaner_contract_supports_trait_object_injection() {
        fn accepts_storage_cleaner(_: Option<&dyn WorkspaceStorageCleaner>) {}
        accepts_storage_cleaner(None);
    }
}
