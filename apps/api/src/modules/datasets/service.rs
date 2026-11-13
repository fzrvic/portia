use std::sync::Arc;
use uuid::Uuid;

use crate::{
    application::ports::{
        dataset::{
            DatasetJobRepository, DatasetReconciliationJobRecord, DatasetRepository,
            DatasetWorkflowLauncher,
        },
        lake::LakeRepository,
        task_dispatch::WorkflowDispatchOutboxRepository,
    },
    domain::datasets::{validate_name, Dataset},
};

#[derive(Clone)]
pub struct DatasetApplicationService {
    dataset_repo: Arc<dyn DatasetRepository>,
    lake_repo: Arc<dyn LakeRepository>,
    dataset_job_repo: Arc<dyn DatasetJobRepository>,
    workflow_launcher: Option<Arc<dyn DatasetWorkflowLauncher>>,
    workflow_outbox: Option<Arc<dyn WorkflowDispatchOutboxRepository>>,
}

impl DatasetApplicationService {
    pub fn new(
        dataset_repo: Arc<dyn DatasetRepository>,
        lake_repo: Arc<dyn LakeRepository>,
        dataset_job_repo: Arc<dyn DatasetJobRepository>,
    ) -> Self {
        Self {
            dataset_repo,
            lake_repo,
            dataset_job_repo,
            workflow_launcher: None,
            workflow_outbox: None,
        }
    }

    pub fn with_launcher(
        dataset_repo: Arc<dyn DatasetRepository>,
        lake_repo: Arc<dyn LakeRepository>,
        dataset_job_repo: Arc<dyn DatasetJobRepository>,
        workflow_launcher: Arc<dyn DatasetWorkflowLauncher>,
    ) -> Self {
        Self {
            dataset_repo,
            lake_repo,
            dataset_job_repo,
            workflow_launcher: Some(workflow_launcher),
            workflow_outbox: None,
        }
    }

    pub fn with_outbox(mut self, outbox: Arc<dyn WorkflowDispatchOutboxRepository>) -> Self {
        self.workflow_outbox = Some(outbox);
        self
    }

    pub async fn create_dataset(
        &self,
        workspace_id: Uuid,
        raw_name: String,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<DatasetReconciliationJobRecord, String> {
        let job = self
            .prepare_create_reconciliation(workspace_id, raw_name, description, lake_table_ids)
            .await?;
        self.dispatch_job(workspace_id, &job).await?;
        Ok(job)
    }

    pub async fn update_dataset(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<DatasetReconciliationJobRecord, String> {
        let job = self
            .prepare_update_reconciliation(workspace_id, dataset_id, description, lake_table_ids)
            .await?;
        self.dispatch_job(workspace_id, &job).await?;
        Ok(job)
    }

    pub async fn delete_dataset(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
    ) -> Result<DatasetReconciliationJobRecord, String> {
        let job = self
            .prepare_delete_reconciliation(workspace_id, dataset_id)
            .await?;
        self.dispatch_job(workspace_id, &job).await?;
        Ok(job)
    }

    async fn dispatch_job(
        &self,
        workspace_id: Uuid,
        job: &DatasetReconciliationJobRecord,
    ) -> Result<(), String> {
        if let Some(launcher) = &self.workflow_launcher {
            if let Err(error) = launcher.start_reconciliation(workspace_id, job.id).await {
                let _ = self
                    .dataset_job_repo
                    .fail_reconciliation_job(job.id, &error)
                    .await;
                return Err(format!("Unable to start dataset reconciliation: {error}"));
            }
        }
        Ok(())
    }

    pub async fn list_datasets(&self, workspace_id: Uuid) -> Result<Vec<Dataset>, String> {
        self.dataset_repo.list(workspace_id).await
    }

    pub async fn find_dataset(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
    ) -> Result<Option<Dataset>, String> {
        self.dataset_repo.find(workspace_id, dataset_id).await
    }

    pub async fn get_reconciliation_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetReconciliationJobRecord>, String> {
        self.dataset_job_repo
            .get_dataset_reconciliation_job(workspace_id, job_id)
            .await
    }

    pub async fn prepare_create_reconciliation(
        &self,
        workspace_id: Uuid,
        raw_name: String,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<DatasetReconciliationJobRecord, String> {
        let name = validate_name(&raw_name)?;
        let exists = self.dataset_repo.exists(workspace_id, &name).await?;
        if exists {
            return Err("Dataset name already exists".to_string());
        }

        if !lake_table_ids.is_empty() {
            let valid = self
                .lake_repo
                .verify_lake_tables_exist(workspace_id, &lake_table_ids)
                .await?;
            if !valid {
                return Err("Select valid lake tables".to_string());
            }
        }

        let job_id = Uuid::new_v4();
        let dataset_id = Uuid::new_v4();
        let workflow_id = format!("dataset-reconciliation-{job_id}");

        let job = self
            .dataset_job_repo
            .create_reconciliation_job(
                job_id,
                workspace_id,
                dataset_id,
                "CREATE",
                Some(name.clone()),
                description.clone().filter(|v| !v.trim().is_empty()),
                lake_table_ids.clone(),
                workflow_id.clone(),
            )
            .await?;

        self.enqueue_outbox_if_configured(
            job_id,
            workspace_id,
            dataset_id,
            "CREATE",
            Some(name),
            description.filter(|v| !v.trim().is_empty()),
            lake_table_ids,
            workflow_id,
        )
        .await?;

        Ok(job)
    }

    pub async fn prepare_update_reconciliation(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
        description: Option<String>,
        lake_table_ids: Vec<Uuid>,
    ) -> Result<DatasetReconciliationJobRecord, String> {
        let dataset = self
            .dataset_repo
            .find(workspace_id, dataset_id)
            .await?
            .ok_or_else(|| "Dataset not found".to_string())?;

        if !lake_table_ids.is_empty() {
            let valid = self
                .lake_repo
                .verify_lake_tables_exist(workspace_id, &lake_table_ids)
                .await?;
            if !valid {
                return Err("Select valid lake tables".to_string());
            }
        }

        let job_id = Uuid::new_v4();
        let workflow_id = format!("dataset-reconciliation-{job_id}");
        let operation_name = dataset.name.to_string();
        let desc = description.filter(|v| !v.trim().is_empty());

        let job = self
            .dataset_job_repo
            .create_reconciliation_job(
                job_id,
                workspace_id,
                dataset_id,
                "UPDATE",
                Some(operation_name.clone()),
                desc.clone(),
                lake_table_ids.clone(),
                workflow_id.clone(),
            )
            .await?;

        self.enqueue_outbox_if_configured(
            job_id,
            workspace_id,
            dataset_id,
            "UPDATE",
            Some(operation_name),
            desc,
            lake_table_ids,
            workflow_id,
        )
        .await?;

        Ok(job)
    }

    pub async fn prepare_delete_reconciliation(
        &self,
        workspace_id: Uuid,
        dataset_id: Uuid,
    ) -> Result<DatasetReconciliationJobRecord, String> {
        let dataset = self.dataset_repo.find(workspace_id, dataset_id).await?;

        if dataset.is_none() {
            return Err("Dataset not found".to_string());
        }

        let job_id = Uuid::new_v4();
        let workflow_id = format!("dataset-reconciliation-{job_id}");

        let job = self
            .dataset_job_repo
            .create_reconciliation_job(
                job_id,
                workspace_id,
                dataset_id,
                "DELETE",
                None,
                None,
                vec![],
                workflow_id.clone(),
            )
            .await?;

        self.enqueue_outbox_if_configured(
            job_id,
            workspace_id,
            dataset_id,
            "DELETE",
            None,
            None,
            vec![],
            workflow_id,
        )
        .await?;

        Ok(job)
    }

    async fn enqueue_outbox_if_configured(
        &self,
        job_id: Uuid,
        workspace_id: Uuid,
        dataset_id: Uuid,
        operation: &str,
        name: Option<String>,
        description: Option<String>,
        table_ids: Vec<Uuid>,
        workflow_id: String,
    ) -> Result<(), String> {
        if let Some(outbox) = &self.workflow_outbox {
            let command = crate::domain::tasks::DatasetReconciliationCommand::new(
                job_id,
                workspace_id,
                dataset_id,
                operation,
                name,
                description,
                table_ids,
            )?;
            let dispatch_envelope =
                crate::application::ports::task_dispatch::WorkflowDispatchEnvelope::from_command(
                    crate::application::durable_tasks::DurableTaskKind::DatasetReconciliation,
                    job_id,
                    workspace_id,
                    workflow_id,
                    &command,
                )?;
            if let Err(error) = outbox.enqueue(&dispatch_envelope).await {
                let _ = self
                    .dataset_job_repo
                    .fail_reconciliation_job(job_id, &error)
                    .await;
                return Err(error);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    use super::DatasetApplicationService;
    use crate::{
        application::ports::{
            dataset::{
                DatasetJobRepository, DatasetReconciliationJobRecord, DatasetRepository,
            },
            lake::LakeRepository,
        },
        domain::{
            datasets::{Dataset, DatasetName},
            lake::{LakeProducer, LakeTable},
        },
    };

    #[derive(Default)]
    struct MockDatasetRepository {
        datasets: Mutex<Vec<Dataset>>,
    }

    #[async_trait::async_trait]
    impl DatasetRepository for MockDatasetRepository {
        async fn find_referencing_dataset_names(
            &self,
            _workspace_id: Uuid,
            _lake_table_id: Uuid,
        ) -> Result<Vec<String>, String> {
            Ok(vec![])
        }

        async fn list(&self, workspace_id: Uuid) -> Result<Vec<Dataset>, String> {
            Ok(self
                .datasets
                .lock()
                .unwrap()
                .iter()
                .filter(|d| d.workspace_id == workspace_id)
                .cloned()
                .collect())
        }

        async fn find(
            &self,
            workspace_id: Uuid,
            dataset_id: Uuid,
        ) -> Result<Option<Dataset>, String> {
            Ok(self
                .datasets
                .lock()
                .unwrap()
                .iter()
                .find(|d| d.workspace_id == workspace_id && d.id == dataset_id)
                .cloned())
        }

        async fn exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, String> {
            Ok(self
                .datasets
                .lock()
                .unwrap()
                .iter()
                .any(|d| d.workspace_id == workspace_id && d.name.as_str() == name))
        }

        async fn create(
            &self,
            id: Uuid,
            workspace_id: Uuid,
            name: String,
            description: Option<String>,
            lake_table_ids: Vec<Uuid>,
        ) -> Result<Dataset, String> {
            let dataset_name = DatasetName::new(&name)?;
            let d = Dataset::new(
                id,
                workspace_id,
                dataset_name,
                description,
                lake_table_ids,
                chrono::Utc::now(),
            );
            self.datasets.lock().unwrap().push(d.clone());
            Ok(d)
        }

        async fn update(
            &self,
            workspace_id: Uuid,
            dataset_id: Uuid,
            description: Option<String>,
            lake_table_ids: Vec<Uuid>,
        ) -> Result<Dataset, String> {
            let mut lock = self.datasets.lock().unwrap();
            let d = lock
                .iter_mut()
                .find(|d| d.workspace_id == workspace_id && d.id == dataset_id)
                .ok_or_else(|| "Dataset not found".to_string())?;
            d.update_metadata(description);
            d.set_table_ids(lake_table_ids);
            Ok(d.clone())
        }

        async fn delete(&self, workspace_id: Uuid, dataset_id: Uuid) -> Result<(), String> {
            self.datasets
                .lock()
                .unwrap()
                .retain(|d| !(d.workspace_id == workspace_id && d.id == dataset_id));
            Ok(())
        }
    }

    #[derive(Default)]
    struct MockLakeRepository {
        existing_tables: Vec<Uuid>,
    }

    #[async_trait::async_trait]
    impl LakeRepository for MockLakeRepository {
        async fn is_raw_asset_referenced(
            &self,
            _workspace_id: Uuid,
            _asset_id: Uuid,
        ) -> Result<bool, String> {
            Ok(false)
        }

        async fn list_lake_tables(
            &self,
            _workspace_id: Uuid,
        ) -> Result<Vec<LakeTable>, String> {
            Ok(vec![])
        }
        async fn find_lake_table(
            &self,
            _workspace_id: Uuid,
            _table_id: Uuid,
        ) -> Result<Option<LakeTable>, String> {
            Ok(None)
        }
        async fn find_lake_table_origin(
            &self,
            _workspace_id: Uuid,
            _table_id: Uuid,
        ) -> Result<Option<LakeProducer>, String> {
            Ok(None)
        }
        async fn lake_table_name_exists(
            &self,
            _workspace_id: Uuid,
            _name: &str,
        ) -> Result<bool, String> {
            Ok(false)
        }
        async fn create_lake_table(
            &self,
            _workspace_id: Uuid,
            _name: &str,
            _source_table_name: Option<&str>,
            _raw_file_id: Option<Uuid>,
            _origin: LakeProducer,
            _row_count: i64,
            _schema_json: serde_json::Value,
        ) -> Result<LakeTable, String> {
            Err("not implemented in mock".to_string())
        }
        async fn register_raw_file_table(
            &self,
            _workspace_id: Uuid,
            _raw_file_id: Uuid,
            _name: &str,
            _source_table_name: Option<&str>,
            _row_count: i64,
            _schema_json: serde_json::Value,
        ) -> Result<LakeTable, String> {
            Err("not implemented in mock".to_string())
        }
        async fn delete_lake_table(
            &self,
            _workspace_id: Uuid,
            _table_id: Uuid,
        ) -> Result<Result<(), String>, String> {
            Ok(Ok(()))
        }
        async fn verify_lake_tables_exist(
            &self,
            _workspace_id: Uuid,
            table_ids: &[Uuid],
        ) -> Result<bool, String> {
            Ok(table_ids.iter().all(|id| self.existing_tables.contains(id)))
        }
        async fn register_dbt_materialization(
            &self,
            _workspace_id: Uuid,
            _model_id: Uuid,
            _revision_id: Uuid,
            _run_id: Uuid,
            _name: &str,
            _source_relation: &str,
            _row_count: i64,
            _schema_json: serde_json::Value,
        ) -> Result<LakeTable, String> {
            Err("not implemented in mock".to_string())
        }
    }

    #[derive(Default)]
    struct MockDatasetJobRepository {
        jobs: Mutex<Vec<DatasetReconciliationJobRecord>>,
    }

    #[async_trait::async_trait]
    impl DatasetJobRepository for MockDatasetJobRepository {
        async fn create_reconciliation_job(
            &self,
            id: Uuid,
            workspace_id: Uuid,
            dataset_id: Uuid,
            operation: &str,
            requested_name: Option<String>,
            requested_description: Option<String>,
            requested_table_ids: Vec<Uuid>,
            workflow_id: String,
        ) -> Result<DatasetReconciliationJobRecord, String> {
            let job = DatasetReconciliationJobRecord {
                id,
                workspace_id,
                dataset_id,
                operation: operation.to_string(),
                requested_name,
                requested_description,
                requested_table_ids: serde_json::to_value(requested_table_ids).unwrap(),
                workflow_id,
                status: "PENDING".to_string(),
                error_message: None,
                created_at: chrono::Utc::now(),
                started_at: None,
                completed_at: None,
            };
            self.jobs.lock().unwrap().push(job.clone());
            Ok(job)
        }

        async fn fail_reconciliation_job(&self, id: Uuid, error: &str) -> Result<(), String> {
            let mut lock = self.jobs.lock().unwrap();
            if let Some(j) = lock.iter_mut().find(|j| j.id == id) {
                j.status = "FAILED".to_string();
                j.error_message = Some(error.to_string());
            }
            Ok(())
        }

        async fn get_dataset_reconciliation_job(
            &self,
            workspace_id: Uuid,
            job_id: Uuid,
        ) -> Result<Option<DatasetReconciliationJobRecord>, String> {
            Ok(self
                .jobs
                .lock()
                .unwrap()
                .iter()
                .find(|j| j.workspace_id == workspace_id && j.id == job_id)
                .cloned())
        }

        async fn start_reconciliation_job(
            &self,
            job_id: Uuid,
        ) -> Result<Option<DatasetReconciliationJobRecord>, String> {
            let mut lock = self.jobs.lock().unwrap();
            if let Some(j) = lock.iter_mut().find(|j| j.id == job_id) {
                j.status = "RUNNING".to_string();
                j.started_at = Some(chrono::Utc::now());
                Ok(Some(j.clone()))
            } else {
                Ok(None)
            }
        }

        async fn complete_reconciliation_job(&self, id: Uuid) -> Result<(), String> {
            let mut lock = self.jobs.lock().unwrap();
            if let Some(j) = lock.iter_mut().find(|j| j.id == id) {
                j.status = "COMPLETED".to_string();
                j.completed_at = Some(chrono::Utc::now());
            }
            Ok(())
        }

        async fn find_reconciliation_job_by_id(
            &self,
            job_id: Uuid,
        ) -> Result<Option<DatasetReconciliationJobRecord>, String> {
            Ok(self
                .jobs
                .lock()
                .unwrap()
                .iter()
                .find(|j| j.id == job_id)
                .cloned())
        }
    }

    #[tokio::test]
    async fn prepare_create_reconciliation_validates_name_and_existing_tables() {
        let table_id = Uuid::new_v4();
        let lake_repo = Arc::new(MockLakeRepository {
            existing_tables: vec![table_id],
        });
        let dataset_repo = Arc::new(MockDatasetRepository::default());
        let job_repo = Arc::new(MockDatasetJobRepository::default());
        let service = DatasetApplicationService::new(dataset_repo, lake_repo, job_repo);
        let workspace_id = Uuid::new_v4();

        let job = service
            .prepare_create_reconciliation(
                workspace_id,
                "sales_metrics".to_string(),
                Some("All sales metrics".to_string()),
                vec![table_id],
            )
            .await
            .unwrap();

        assert_eq!(job.operation, "CREATE");
        assert_eq!(job.requested_name.as_deref(), Some("sales_metrics"));

        let fetched = service
            .get_reconciliation_job(workspace_id, job.id)
            .await
            .unwrap();
        assert!(fetched.is_some());
        assert_eq!(fetched.unwrap().id, job.id);

        // Reject duplicate name
        let dataset_repo = Arc::new(MockDatasetRepository::default());
        let _ = dataset_repo
            .create(
                job.dataset_id,
                workspace_id,
                "sales_metrics".to_string(),
                None,
                vec![],
            )
            .await
            .unwrap();
        let lake_repo = Arc::new(MockLakeRepository {
            existing_tables: vec![table_id],
        });
        let job_repo = Arc::new(MockDatasetJobRepository::default());
        let service = DatasetApplicationService::new(dataset_repo, lake_repo, job_repo);

        let dup_res = service
            .prepare_create_reconciliation(
                workspace_id,
                "sales_metrics".to_string(),
                None,
                vec![table_id],
            )
            .await;
        assert!(dup_res.is_err());
        assert_eq!(dup_res.unwrap_err(), "Dataset name already exists");
    }

    struct MockDatasetLauncher {
        dispatched: Mutex<Vec<(Uuid, Uuid)>>,
        fail: bool,
    }

    #[async_trait::async_trait]
    impl crate::application::ports::dataset::DatasetWorkflowLauncher for MockDatasetLauncher {
        async fn start_reconciliation(
            &self,
            workspace_id: Uuid,
            job_id: Uuid,
        ) -> Result<(), String> {
            if self.fail {
                return Err("temporal worker offline".to_string());
            }
            self.dispatched.lock().unwrap().push((workspace_id, job_id));
            Ok(())
        }
    }

    #[tokio::test]
    async fn create_dataset_dispatches_workflow_and_handles_failures() {
        let table_id = Uuid::new_v4();
        let lake_repo = Arc::new(MockLakeRepository {
            existing_tables: vec![table_id],
        });
        let dataset_repo = Arc::new(MockDatasetRepository::default());
        let job_repo = Arc::new(MockDatasetJobRepository::default());
        let launcher = Arc::new(MockDatasetLauncher {
            dispatched: Mutex::new(Vec::new()),
            fail: false,
        });
        let service = DatasetApplicationService::with_launcher(
            dataset_repo.clone(),
            lake_repo.clone(),
            job_repo.clone(),
            launcher.clone(),
        );
        let workspace_id = Uuid::new_v4();

        let job = service
            .create_dataset(
                workspace_id,
                "orders_dataset".to_string(),
                None,
                vec![table_id],
            )
            .await
            .unwrap();

        assert_eq!(job.operation, "CREATE");
        assert_eq!(launcher.dispatched.lock().unwrap().len(), 1);
        assert_eq!(
            launcher.dispatched.lock().unwrap()[0],
            (workspace_id, job.id)
        );

        // Test failure rollback
        let fail_launcher = Arc::new(MockDatasetLauncher {
            dispatched: Mutex::new(Vec::new()),
            fail: true,
        });
        let fail_service = DatasetApplicationService::with_launcher(
            dataset_repo,
            lake_repo,
            job_repo.clone(),
            fail_launcher,
        );

        let err = fail_service
            .create_dataset(
                workspace_id,
                "failed_dataset".to_string(),
                None,
                vec![table_id],
            )
            .await
            .unwrap_err();

        assert!(err.contains("temporal worker offline"));
        let failed_job = job_repo
            .jobs
            .lock()
            .unwrap()
            .iter()
            .find(|j| j.requested_name.as_deref() == Some("failed_dataset"))
            .cloned()
            .unwrap();
        assert_eq!(failed_job.status, "FAILED");
    }
}
