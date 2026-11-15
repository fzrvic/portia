use chrono::{DateTime, Utc};

use sqlx::{FromRow, PgPool};

use uuid::Uuid;

use super::model::{CreateEnvironmentInput, DataEnvironment};

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait EnvironmentRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<DataEnvironment>, String>;
    async fn find(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<Option<DataEnvironment>, String>;
    async fn create(
        &self,
        workspace_id: Uuid,
        input: CreateEnvironmentInput,
    ) -> Result<DataEnvironment, String>;
    async fn update_config(
        &self,
        environment_id: Uuid,
        config: serde_json::Value,
    ) -> Result<DataEnvironment, String>;
    async fn delete(&self, environment_id: Uuid) -> Result<(), String>;
    async fn list_all(&self) -> Result<Vec<DataEnvironment>, String>;
    async fn legacy_workspace_ids(&self) -> Result<Vec<Uuid>, String>;
    async fn delete_legacy(&self, workspace_id: Uuid) -> Result<u64, String>;
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct DataEnvironmentRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub provider_type: String,
    pub engine_type: String,
    pub storage_type: String,
    pub config: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl TryFrom<DataEnvironmentRow> for DataEnvironment {
    type Error = String;

    fn try_from(row: DataEnvironmentRow) -> Result<Self, Self::Error> {
        let provider_type = row.provider_type.parse()?;
        Ok(Self {
            id: row.id,
            workspace_id: row.workspace_id,
            name: row.name,
            provider_type,
            engine_type: row.engine_type,
            storage_type: row.storage_type,
            config: row.config,
            created_at: row.created_at,
        })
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
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<DataEnvironment>, String> {
        let rows = sqlx::query_as::<_, DataEnvironmentRow>(
            "SELECT * FROM data_environments WHERE workspace_id = $1 AND provider_type = 'DUCKDB' ORDER BY created_at ASC",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
    ) -> Result<Option<DataEnvironment>, String> {
        let row = sqlx::query_as::<_, DataEnvironmentRow>(
            "SELECT * FROM data_environments WHERE id = $1 AND workspace_id = $2 AND provider_type = 'DUCKDB'",
        )
        .bind(environment_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        row.map(TryInto::try_into).transpose()
    }

    async fn create(
        &self,
        workspace_id: Uuid,
        input: CreateEnvironmentInput,
    ) -> Result<DataEnvironment, String> {
        let engine_type = match input.provider_type.as_str() {
            "DUCKDB" => "DUCKDB_FILE",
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

        environment.try_into()
    }

    async fn update_config(
        &self,
        environment_id: Uuid,
        config: serde_json::Value,
    ) -> Result<DataEnvironment, String> {
        sqlx::query_as::<_, DataEnvironmentRow>(
            "UPDATE data_environments SET config=$1 WHERE id=$2 AND provider_type = 'DUCKDB' RETURNING *",
        )
        .bind(config)
        .bind(environment_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Data environment not found".to_string())?
        .try_into()
    }

    async fn delete(&self, environment_id: Uuid) -> Result<(), String> {
        sqlx::query("DELETE FROM data_environments WHERE id=$1")
            .bind(environment_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn list_all(&self) -> Result<Vec<DataEnvironment>, String> {
        let rows = sqlx::query_as::<_, DataEnvironmentRow>(
            "SELECT * FROM data_environments WHERE provider_type = 'DUCKDB' ORDER BY created_at",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn legacy_workspace_ids(&self) -> Result<Vec<Uuid>, String> {
        sqlx::query_scalar::<_, Uuid>(
            "SELECT DISTINCT workspace_id FROM data_environments WHERE provider_type = 'LOCAL' OR engine_type = 'DUCKDB_WASM' OR storage_type = 'LOCAL_VFS'",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }

    async fn delete_legacy(&self, workspace_id: Uuid) -> Result<u64, String> {
        Ok(sqlx::query(
            "DELETE FROM data_environments WHERE workspace_id = $1 AND (provider_type = 'LOCAL' OR engine_type = 'DUCKDB_WASM' OR storage_type = 'LOCAL_VFS')",
        )
        .bind(workspace_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?
        .rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use uuid::Uuid;

    use super::{DataEnvironment, DataEnvironmentRow, EnvironmentRepository};
    use crate::environments::ProviderType;
    use crate::environments::schema::EnvironmentSchemaInspector;

    #[test]
    fn repository_contract_supports_trait_object_injection() {
        fn accepts_env_repo(_: Option<&dyn EnvironmentRepository>) {}
        fn accepts_inspector(_: Option<&dyn EnvironmentSchemaInspector>) {}
        accepts_env_repo(None);
        accepts_inspector(None);
    }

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
            config: serde_json::json!({"db_path": "/tmp/duck.db"}),
            created_at: now,
        };

        let legacy = DataEnvironmentRow {
            provider_type: "SQLITE".to_string(),
            ..row.clone()
        };
        assert!(DataEnvironment::try_from(legacy)
            .unwrap_err()
            .contains("Unsupported provider"));
        let record: DataEnvironment = row.try_into().unwrap();
        assert_eq!(record.id, id);
        assert_eq!(record.workspace_id, workspace_id);
        assert_eq!(record.name, "DuckDB Engine Environment");
        assert_eq!(record.provider_type, ProviderType::DuckDb);
        assert_eq!(record.engine_type, "DUCKDB_FILE");
        assert_eq!(record.storage_type, "BACKEND_FILE");
        assert_eq!(
            record.config,
            serde_json::json!({"db_path": "/tmp/duck.db"})
        );
        assert_eq!(record.created_at, now);
    }
}
