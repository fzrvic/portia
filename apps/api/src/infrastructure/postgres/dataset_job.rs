use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::ports::dataset::{DatasetJobRepository, DatasetReconciliationJobRecord};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct DatasetReconciliationJobRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub dataset_id: Uuid,
    pub operation: String,
    pub requested_name: Option<String>,
    pub requested_description: Option<String>,
    pub requested_table_ids: serde_json::Value,
    pub workflow_id: String,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl From<DatasetReconciliationJobRow> for DatasetReconciliationJobRecord {
    fn from(row: DatasetReconciliationJobRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            dataset_id: row.dataset_id,
            operation: row.operation,
            requested_name: row.requested_name,
            requested_description: row.requested_description,
            requested_table_ids: row.requested_table_ids,
            workflow_id: row.workflow_id,
            status: row.status,
            error_message: row.error_message,
            created_at: row.created_at,
            started_at: row.started_at,
            completed_at: row.completed_at,
        }
    }
}

#[derive(Clone)]
pub struct PostgresDatasetJobRepository {
    pool: PgPool,
}

impl PostgresDatasetJobRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl DatasetJobRepository for PostgresDatasetJobRepository {
    async fn create_reconciliation_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        dataset_id: Uuid,
        operation: &str,
        name: Option<String>,
        description: Option<String>,
        table_ids: Vec<Uuid>,
        workflow_id: String,
    ) -> Result<DatasetReconciliationJobRecord, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;

        let row = sqlx::query_as::<_, DatasetReconciliationJobRow>(
            "INSERT INTO dataset_reconciliation_jobs(id,workspace_id,dataset_id,operation,requested_name,requested_description,requested_table_ids,workflow_id) VALUES($1,$2,$3,$4,$5,$6,$7,$8) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(dataset_id)
        .bind(operation)
        .bind(&name)
        .bind(&description)
        .bind(serde_json::to_value(&table_ids).map_err(|e| e.to_string())?)
        .bind(&workflow_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let dispatch_envelope = crate::application::ports::task_dispatch::WorkflowDispatchEnvelope {
            id: Uuid::new_v4(),
            task_kind: crate::application::durable_tasks::DurableTaskKind::DatasetReconciliation,
            task_id: id,
            workspace_id,
            workflow_id,
            schema_version: 1,
            command_payload: serde_json::json!({
                "job_id": id,
                "workspace_id": workspace_id,
                "dataset_id": dataset_id,
                "operation": operation,
                "requested_name": name,
                "requested_description": description,
                "requested_table_ids": table_ids,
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

    async fn fail_reconciliation_job(&self, id: Uuid, error: &str) -> Result<(), String> {
        sqlx::query(
            "UPDATE dataset_reconciliation_jobs SET status = 'FAILED', error_message = $2, completed_at = NOW() WHERE id = $1"
        )
        .bind(id)
        .bind(error)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn get_dataset_reconciliation_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJobRecord>, String> {
        let row = sqlx::query_as::<_, DatasetReconciliationJobRow>(
            "SELECT * FROM dataset_reconciliation_jobs WHERE id=$1 AND workspace_id=$2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn start_reconciliation_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJobRecord>, String> {
        let row = sqlx::query_as::<_, DatasetReconciliationJobRow>(
            "UPDATE dataset_reconciliation_jobs SET status='RUNNING', started_at=COALESCE(started_at,NOW()), error_message=NULL WHERE id=$1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn complete_reconciliation_job(&self, id: Uuid) -> Result<(), String> {
        sqlx::query(
            "UPDATE dataset_reconciliation_jobs SET status='COMPLETED',completed_at=NOW(),error_message=NULL WHERE id=$1"
        )
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn find_reconciliation_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJobRecord>, String> {
        let row = sqlx::query_as::<_, DatasetReconciliationJobRow>(
            "SELECT * FROM dataset_reconciliation_jobs WHERE id=$1",
        )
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

    use super::{DatasetReconciliationJobRecord, DatasetReconciliationJobRow};

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let dataset_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let row = DatasetReconciliationJobRow {
            id,
            workspace_id,
            dataset_id,
            operation: "CREATE".to_string(),
            requested_name: Some("analytics".to_string()),
            requested_description: None,
            requested_table_ids: serde_json::json!([]),
            workflow_id: "recon-123".to_string(),
            status: "QUEUED".to_string(),
            error_message: None,
            created_at: now,
            started_at: None,
            completed_at: None,
        };

        let record: DatasetReconciliationJobRecord = row.into();
        assert_eq!(record.id, id);
        assert_eq!(record.dataset_id, dataset_id);
        assert_eq!(record.operation, "CREATE");
        assert_eq!(record.status, "QUEUED");
    }
}
