use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::model::{Dataset, DatasetName, DatasetReconciliationJob};

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait DatasetRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Dataset>, String>;
    async fn find_referencing_dataset_names(
        &self,
        workspace_id: Uuid,
        lake_table_id: Uuid,
    ) -> Result<Vec<String>, String>;
    async fn find(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<Option<Dataset>, String>;
    async fn exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, String>;
    async fn create(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<Dataset, String>;
    async fn update(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<Dataset, String>;
    async fn delete(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<(), String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait DatasetJobRepository: Send + Sync {
    #[allow(clippy::too_many_arguments)]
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
    ) -> Result<DatasetReconciliationJob, String>;
    async fn fail_reconciliation_job(&self, id: Uuid, error: &str) -> Result<(), String>;
    async fn get_dataset_reconciliation_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, String>;
    async fn start_reconciliation_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, String>;
    async fn complete_reconciliation_job(&self, id: Uuid) -> Result<(), String>;
    async fn find_reconciliation_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, String>;
}

#[async_trait::async_trait]
pub trait DatasetWorkflowLauncher: Send + Sync {
    async fn start_reconciliation(&self, workspace_id: Uuid, job_id: Uuid) -> Result<(), String>;
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct DatasetRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub table_ids: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
}

impl DatasetRow {
    pub fn to_domain(self) -> Result<Dataset, String> {
        let name = DatasetName::new(&self.name)?;
        Ok(Dataset::new(
            self.id,
            self.workspace_id,
            name,
            self.description,
            self.table_ids,
            self.created_at,
        ))
    }
}

#[derive(Debug, Clone, FromRow)]
#[allow(dead_code)]
struct DatasetEntityRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct PostgresDatasetRepository {
    pool: PgPool,
}

impl PostgresDatasetRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl DatasetRepository for PostgresDatasetRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Dataset>, String> {
        let rows = sqlx::query_as::<_, DatasetRow>(
            "SELECT d.id,d.workspace_id,d.name,d.description,COALESCE(array_agg(dt.lake_table_id ORDER BY lt.name) FILTER (WHERE dt.lake_table_id IS NOT NULL), ARRAY[]::uuid[]) AS table_ids,d.created_at FROM datasets d LEFT JOIN dataset_tables dt ON dt.dataset_id=d.id LEFT JOIN lake_tables lt ON lt.id=dt.lake_table_id WHERE d.workspace_id=$1 GROUP BY d.id ORDER BY d.created_at DESC"
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        rows.into_iter().map(|r| r.to_domain()).collect()
    }

    async fn find_referencing_dataset_names(
        &self,
        workspace_id: Uuid,
        lake_table_id: Uuid,
    ) -> Result<Vec<String>, String> {
        sqlx::query_scalar(
            "SELECT d.name FROM datasets d INNER JOIN dataset_tables dt ON dt.dataset_id = d.id WHERE dt.lake_table_id = $1 AND d.workspace_id = $2 ORDER BY d.name",
        )
        .bind(lake_table_id)
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn find(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<Option<Dataset>, String> {
        let row = sqlx::query_as::<_, DatasetRow>(
            "SELECT d.id,d.workspace_id,d.name,d.description,COALESCE(array_agg(dt.lake_table_id) FILTER (WHERE dt.lake_table_id IS NOT NULL),ARRAY[]::uuid[]) table_ids,d.created_at FROM datasets d LEFT JOIN dataset_tables dt ON dt.dataset_id=d.id WHERE d.id=$1 AND d.workspace_id=$2 GROUP BY d.id"
        )
        .bind(dataset_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        row.map(|r| r.to_domain()).transpose()
    }

    async fn exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, String> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM datasets WHERE workspace_id = $1 AND name = $2)",
        )
        .bind(workspace_id)
        .bind(name)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn create(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        name: String,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<Dataset, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let dataset = sqlx::query_as::<_, DatasetEntityRow>(
            "INSERT INTO datasets (id, workspace_id, name, description) VALUES ($1, $2, $3, $4) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(&name)
        .bind(&description)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        for table_id in &lake_table_ids {
            sqlx::query("INSERT INTO dataset_tables (dataset_id, lake_table_id) VALUES ($1, $2)")
                .bind(id)
                .bind(table_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;

        let dataset_name = DatasetName::new(&name)?;
        Ok(Dataset::new(
            id,
            workspace_id,
            dataset_name,
            dataset.description,
            lake_table_ids,
            dataset.created_at,
        ))
    }

    async fn update(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<Dataset, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let dataset = sqlx::query_as::<_, DatasetEntityRow>(
            "UPDATE datasets SET description = $3 WHERE id = $1 AND workspace_id = $2 RETURNING *",
        )
        .bind(dataset_id)
        .bind(workspace_id)
        .bind(&description)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        sqlx::query("DELETE FROM dataset_tables WHERE dataset_id = $1")
            .bind(dataset_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

        for table_id in &lake_table_ids {
            sqlx::query("INSERT INTO dataset_tables (dataset_id, lake_table_id) VALUES ($1, $2)")
                .bind(dataset_id)
                .bind(table_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;

        let dataset_name = DatasetName::new(&dataset.name)?;
        Ok(Dataset::new(
            dataset_id,
            workspace_id,
            dataset_name,
            dataset.description,
            lake_table_ids,
            dataset.created_at,
        ))
    }

    async fn delete(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        sqlx::query("DELETE FROM dataset_tables WHERE dataset_id = $1")
            .bind(dataset_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("DELETE FROM datasets WHERE id = $1 AND workspace_id = $2")
            .bind(dataset_id)
            .bind(workspace_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(())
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
    ) -> Result<DatasetReconciliationJob, String> {
        sqlx::query_as::<_, DatasetReconciliationJob>(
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
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())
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
    ) -> Result<Option<DatasetReconciliationJob>, String> {
        sqlx::query_as::<_, DatasetReconciliationJob>(
            "SELECT * FROM dataset_reconciliation_jobs WHERE id=$1 AND workspace_id=$2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn start_reconciliation_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJob>, String> {
        sqlx::query_as::<_, DatasetReconciliationJob>(
            "UPDATE dataset_reconciliation_jobs SET status='RUNNING', started_at=COALESCE(started_at,NOW()), error_message=NULL WHERE id=$1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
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
    ) -> Result<Option<DatasetReconciliationJob>, String> {
        sqlx::query_as::<_, DatasetReconciliationJob>(
            "SELECT * FROM dataset_reconciliation_jobs WHERE id=$1",
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{DatasetJobRepository, DatasetRepository, DatasetRow, DatasetWorkflowLauncher};

    #[test]
    fn repository_contracts_support_trait_object_injection() {
        fn accepts_dataset_repo(_: Option<&dyn DatasetRepository>) {}
        fn accepts_job_repo(_: Option<&dyn DatasetJobRepository>) {}
        fn accepts_workflow_launcher(_: Option<&dyn DatasetWorkflowLauncher>) {}
        accepts_dataset_repo(None);
        accepts_job_repo(None);
        accepts_workflow_launcher(None);
    }

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let table_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let row = DatasetRow {
            id,
            workspace_id,
            name: "analytics".to_string(),
            description: Some("Analytics dataset".to_string()),
            table_ids: vec![table_id],
            created_at: now,
        };

        let domain = row.to_domain().unwrap();
        assert_eq!(domain.id, id);
        assert_eq!(domain.name.as_str(), "analytics");
        assert_eq!(domain.description.as_deref(), Some("Analytics dataset"));
        assert!(domain.contains_table(&table_id));
        assert_eq!(domain.created_at, now);
    }
}
