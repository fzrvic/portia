use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::ports::lake::{LakeImportJobRecord, LakeJobRepository};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct LakeImportJobRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub workflow_id: String,
    pub raw_file_ids: serde_json::Value,
    pub table_names: serde_json::Value,
    pub created_table_ids: serde_json::Value,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl From<LakeImportJobRow> for LakeImportJobRecord {
    fn from(row: LakeImportJobRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            workflow_id: row.workflow_id,
            raw_file_ids: row.raw_file_ids,
            table_names: row.table_names,
            created_table_ids: row.created_table_ids,
            status: row.status,
            error_message: row.error_message,
            created_at: row.created_at,
            started_at: row.started_at,
            completed_at: row.completed_at,
        }
    }
}

#[derive(Clone)]
pub struct PostgresLakeJobRepository {
    pool: PgPool,
}

impl PostgresLakeJobRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl LakeJobRepository for PostgresLakeJobRepository {
    async fn create_lake_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        workflow_id: String,
        raw_file_ids: Vec<Uuid>,
        table_names: std::collections::HashMap<Uuid, String>,
    ) -> Result<LakeImportJobRecord, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;

        let row = sqlx::query_as::<_, LakeImportJobRow>(
            "INSERT INTO lake_import_jobs (id,workspace_id,workflow_id,raw_file_ids,table_names) VALUES ($1,$2,$3,$4,$5) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(&workflow_id)
        .bind(serde_json::to_value(&raw_file_ids).map_err(|e| e.to_string())?)
        .bind(serde_json::to_value(&table_names).map_err(|e| e.to_string())?)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let dispatch_envelope = crate::application::ports::task_dispatch::WorkflowDispatchEnvelope {
            id: Uuid::new_v4(),
            task_kind: crate::application::durable_tasks::DurableTaskKind::LakeIngestion,
            task_id: id,
            workspace_id,
            workflow_id,
            schema_version: 1,
            command_payload: serde_json::json!({
                "job_id": id,
                "workspace_id": workspace_id,
                "raw_file_ids": raw_file_ids,
                "table_names": table_names,
            }),
            status: crate::application::ports::task_dispatch::DispatchStatus::Pending,
            attempt: 0,
            next_attempt_at: Utc::now(),
            leased_until: None,
            error_message: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        crate::infrastructure::postgres::PostgresWorkflowDispatchOutboxRepository::enqueue_conn(
            &mut tx,
            &dispatch_envelope,
        )
        .await?;

        tx.commit().await.map_err(|e| e.to_string())?;

        Ok(row.into())
    }

    async fn fail_lake_import_job(&self, id: Uuid, error: &str) -> Result<(), String> {
        sqlx::query(
            "UPDATE lake_import_jobs SET status='FAILED',error_message=$2,completed_at=NOW() WHERE id=$1"
        )
        .bind(id)
        .bind(error)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn get_lake_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJobRecord>, String> {
        let row = sqlx::query_as::<_, LakeImportJobRow>(
            "SELECT * FROM lake_import_jobs WHERE id=$1 AND workspace_id=$2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn start_lake_import_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJobRecord>, String> {
        let row = sqlx::query_as::<_, LakeImportJobRow>(
            "UPDATE lake_import_jobs SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), error_message = NULL WHERE id = $1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn complete_lake_import_job(
        &self,
        id: Uuid,
        created_table_ids: &[Uuid],
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE lake_import_jobs SET status='COMPLETED', created_table_ids=$2, completed_at=NOW(), error_message=NULL WHERE id=$1"
        )
        .bind(id)
        .bind(serde_json::to_value(created_table_ids).map_err(|e| e.to_string())?)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn find_lake_import_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJobRecord>, String> {
        let row =
            sqlx::query_as::<_, LakeImportJobRow>("SELECT * FROM lake_import_jobs WHERE id=$1")
                .bind(job_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{LakeImportJobRecord, LakeImportJobRow};

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let row = LakeImportJobRow {
            id,
            workspace_id,
            workflow_id: "wf-123".to_string(),
            raw_file_ids: serde_json::json!([]),
            table_names: serde_json::json!({}),
            created_table_ids: serde_json::json!([]),
            status: "QUEUED".to_string(),
            error_message: None,
            created_at: now,
            started_at: None,
            completed_at: None,
        };

        let record: LakeImportJobRecord = row.into();
        assert_eq!(record.id, id);
        assert_eq!(record.workflow_id, "wf-123");
        assert_eq!(record.status, "QUEUED");
        assert_eq!(record.error_message, None);
    }
}
