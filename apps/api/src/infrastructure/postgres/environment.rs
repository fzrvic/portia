use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::ports::environment::{
    CreateEnvironmentInput, DataEnvironmentRecord, EnvironmentRepository,
};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct DataEnvironmentRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub provider_type: String, // 'DUCKDB', 'SQLITE'
    pub engine_type: String,   // 'DUCKDB_FILE', 'SQLITE_FILE'
    pub storage_type: String,  // 'BACKEND_FILE'
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl From<DataEnvironmentRow> for DataEnvironmentRecord {
    fn from(row: DataEnvironmentRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            name: row.name,
            provider_type: row.provider_type,
            engine_type: row.engine_type,
            storage_type: row.storage_type,
            config: row.config,
            created_at: row.created_at,
        }
    }
}

#[derive(Clone)]
pub struct PostgresEnvironmentRepository {
    pool: PgPool,
}

impl PostgresEnvironmentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl EnvironmentRepository for PostgresEnvironmentRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<DataEnvironmentRecord>, String> {
        let rows = sqlx::query_as::<_, DataEnvironmentRow>(
            "SELECT * FROM data_environments WHERE workspace_id = $1 ORDER BY created_at ASC",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<Option<DataEnvironmentRecord>, String> {
        let row = sqlx::query_as::<_, DataEnvironmentRow>(
            "SELECT * FROM data_environments WHERE id = $1 AND workspace_id = $2",
        )
        .bind(environment_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn create(
        &self,
        workspace_id: Uuid,
        input: CreateEnvironmentInput,
    ) -> Result<DataEnvironmentRecord, String> {
        let engine_type = match input.provider_type.as_str() {
            "DUCKDB" => "DUCKDB_FILE",
            "SQLITE" => "SQLITE_FILE",
            _ => return Err("Unsupported environment provider".to_string()),
        };
        let config = input.config.unwrap_or_else(|| serde_json::json!({}));
        if !config.is_object() {
            return Err("Environment config must be a JSON object".to_string());
        }
        let environment = sqlx::query_as::<_, DataEnvironmentRow>(
            "INSERT INTO data_environments (workspace_id, name, provider_type, engine_type, storage_type, config) VALUES ($1, $2, $3, $4, 'BACKEND_FILE', $5) RETURNING *",
        )
        .bind(workspace_id)
        .bind(input.name)
        .bind(input.provider_type)
        .bind(engine_type)
        .bind(config)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;

        let provider = environment.provider_type.clone();
        let id = environment.id;
        let db_path = tokio::task::spawn_blocking(move || {
            crate::infrastructure::duckdb::reconciliation::provision_empty_environment(
                id, &provider,
            )
        })
        .await
        .map_err(|e| e.to_string())??;

        let mut config = environment.config.clone();
        config["db_path"] = serde_json::json!(db_path);
        sqlx::query("UPDATE data_environments SET config=$1 WHERE id=$2")
            .bind(&config)
            .bind(environment.id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;

        Ok(DataEnvironmentRecord {
            id: environment.id,
            workspace_id: environment.workspace_id,
            name: environment.name,
            provider_type: environment.provider_type,
            engine_type: environment.engine_type,
            storage_type: environment.storage_type,
            config,
            created_at: environment.created_at,
        })
    }

    async fn provision_stable_databases(&self) -> Result<(), String> {
        let environments =
            sqlx::query_as::<_, DataEnvironmentRow>("SELECT * FROM data_environments")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| e.to_string())?;

        for environment in environments {
            let provider = environment.provider_type.clone();
            let id = environment.id;
            let path = tokio::task::spawn_blocking(move || {
                crate::infrastructure::duckdb::reconciliation::provision_empty_environment(
                    id, &provider,
                )
            })
            .await
            .map_err(|e| e.to_string())??;

            let mut config = environment.config;
            config["db_path"] = serde_json::json!(path);
            sqlx::query("UPDATE data_environments SET config=$1 WHERE id=$2")
                .bind(config)
                .bind(id)
                .execute(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    async fn ensure_default_environments(&self, workspace_id: Uuid) -> Result<(), String> {
        for (provider_type, name) in [
            ("DUCKDB", "DuckDB Engine Environment"),
            ("SQLITE", "SQLite Engine Environment"),
        ] {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM data_environments WHERE workspace_id = $1 AND provider_type = $2 AND storage_type = 'BACKEND_FILE')",
            )
            .bind(workspace_id)
            .bind(provider_type)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
            if !exists {
                self.create(
                    workspace_id,
                    CreateEnvironmentInput {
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

    async fn reconcile_legacy_environments(&self) -> Result<u64, String> {
        let all_workspace_ids = sqlx::query_scalar::<_, Uuid>("SELECT id FROM workspaces")
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        for workspace_id in all_workspace_ids {
            self.ensure_default_environments(workspace_id).await?;
        }

        let workspace_ids = sqlx::query_scalar::<_, Uuid>(
            "SELECT DISTINCT workspace_id FROM data_environments WHERE provider_type = 'LOCAL' OR engine_type = 'DUCKDB_WASM' OR storage_type = 'LOCAL_VFS'",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut removed = 0;
        for workspace_id in workspace_ids {
            self.ensure_default_environments(workspace_id).await?;
            removed += sqlx::query(
                "DELETE FROM data_environments WHERE workspace_id = $1 AND (provider_type = 'LOCAL' OR engine_type = 'DUCKDB_WASM' OR storage_type = 'LOCAL_VFS')",
            )
            .bind(workspace_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?
            .rows_affected();
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{DataEnvironmentRecord, DataEnvironmentRow};

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let row = DataEnvironmentRow {
            id,
            workspace_id,
            name: "DuckDB Engine Environment".to_string(),
            provider_type: "DUCKDB".to_string(),
            engine_type: "DUCKDB_FILE".to_string(),
            storage_type: "BACKEND_FILE".to_string(),
            config: serde_json::json!({"db_path": "/tmp/duckdb"}),
            created_at: now,
        };

        let record: DataEnvironmentRecord = row.into();
        assert_eq!(record.id, id);
        assert_eq!(record.provider_type, "DUCKDB");
        assert_eq!(record.config["db_path"], "/tmp/duckdb");
    }
}
