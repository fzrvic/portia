use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::ports::query_execution::{QueryExecutionRecord, QueryExecutionRepository};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct QueryExecutionRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Option<Uuid>,
    pub query_engine_id: Option<Uuid>,
    pub sql_text: String,
    pub purpose: String,
    pub status: String,
    pub execution_time_ms: Option<f64>,
    pub row_count: Option<i32>,
    pub error_message: Option<String>,
    pub cancel_requested: bool,
    pub executed_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl From<QueryExecutionRow> for QueryExecutionRecord {
    fn from(row: QueryExecutionRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            environment_id: row.environment_id,
            query_engine_id: row.query_engine_id,
            sql_text: row.sql_text,
            purpose: row.purpose,
            status: row.status,
            execution_time_ms: row.execution_time_ms,
            row_count: row.row_count,
            error_message: row.error_message,
            cancel_requested: row.cancel_requested,
            executed_at: row.executed_at,
            started_at: row.started_at,
            completed_at: row.completed_at,
        }
    }
}

#[derive(Clone)]
pub struct PostgresQueryExecutionRepository {
    pool: PgPool,
}

impl PostgresQueryExecutionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl QueryExecutionRepository for PostgresQueryExecutionRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<QueryExecutionRecord>, String> {
        let rows = sqlx::query_as::<_, QueryExecutionRow>(
            "SELECT * FROM query_executions WHERE workspace_id = $1 AND purpose = 'EDITOR' ORDER BY executed_at DESC LIMIT 50",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecutionRecord>, String> {
        let row = sqlx::query_as::<_, QueryExecutionRow>(
            "SELECT * FROM query_executions WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn result(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<(String, Option<serde_json::Value>, Option<String>)>, String> {
        sqlx::query_as(
            "SELECT status, result, error_message FROM query_executions WHERE id = $1 AND workspace_id = $2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn cancel(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<QueryExecutionRecord>, String> {
        let row = sqlx::query_as::<_, QueryExecutionRow>(
            "UPDATE query_executions SET cancel_requested = true WHERE id = $1 AND workspace_id = $2 AND status NOT IN ('COMPLETED', 'FAILED') RETURNING *",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn submit(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: &str,
        db_path: &str,
        sql: &str,
        purpose: &str,
    ) -> Result<QueryExecutionRecord, String> {
        let row = sqlx::query_as::<_, QueryExecutionRow>(
            "INSERT INTO query_executions (workspace_id, environment_id, environment_provider, environment_db_path, sql_text, purpose, status)
             VALUES ($1, $2, $3, $4, $5, $6, 'QUEUED') RETURNING *",
        )
        .bind(workspace_id)
        .bind(environment_id)
        .bind(provider)
        .bind(db_path)
        .bind(sql)
        .bind(purpose)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.into())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{QueryExecutionRecord, QueryExecutionRow};

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let row = QueryExecutionRow {
            id,
            workspace_id,
            environment_id: None,
            query_engine_id: None,
            sql_text: "SELECT 1".to_string(),
            purpose: "EDITOR".to_string(),
            status: "QUEUED".to_string(),
            execution_time_ms: None,
            row_count: None,
            error_message: None,
            cancel_requested: false,
            executed_at: now,
            started_at: None,
            completed_at: None,
        };

        let record: QueryExecutionRecord = row.into();
        assert_eq!(record.id, id);
        assert_eq!(record.workspace_id, workspace_id);
        assert_eq!(record.sql_text, "SELECT 1");
        assert_eq!(record.status, "QUEUED");
        assert_eq!(record.cancel_requested, false);
        assert_eq!(record.execution_time_ms, None);
    }
}
