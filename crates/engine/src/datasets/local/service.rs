//! Dataset and environment invariants, separate from persistence and delivery.
use super::{model::*, repository::LocalDatasetRepository};
use crate::{
    lake::local::repository::CatalogRepository,
    local_runtime::{
        cancellation::Cancellation,
        metadata::now_millis,
        model::{LocalTask, RecoveryMode},
        repository::TaskRepository,
    },
};
use serde_json::Value;
use std::sync::Arc;
use uuid::Uuid;
pub struct LocalDatasetService {
    repository: Arc<dyn LocalDatasetRepository>,
    catalog: Arc<dyn CatalogRepository>,
    tasks: Arc<dyn TaskRepository>,
}
impl LocalDatasetService {
    pub fn new(
        repository: Arc<dyn LocalDatasetRepository>,
        catalog: Arc<dyn CatalogRepository>,
        tasks: Arc<dyn TaskRepository>,
    ) -> Self {
        Self {
            repository,
            catalog,
            tasks,
        }
    }
    pub fn datasets(&self, workspace: Uuid) -> Result<Vec<LocalDataset>, String> {
        self.repository.datasets(workspace)
    }
    pub fn environments(&self, workspace: Uuid) -> Result<Vec<LocalEnvironment>, String> {
        self.repository.environments(workspace)
    }
    fn validate(&self, workspace: Uuid, change: &DatasetMutation) -> Result<(), String> {
        match change {
            DatasetMutation::UpdateDataset {
                expected_revision, ..
            }
            | DatasetMutation::DeleteDataset {
                expected_revision, ..
            }
            | DatasetMutation::UpdateEnvironment {
                expected_revision, ..
            } if *expected_revision <= 0 || *expected_revision == i64::MAX => {
                return Err("Invalid expected revision".into())
            }
            _ => {}
        }
        match change {
            DatasetMutation::CreateDataset { name, .. } => {
                if dataset_name(name)? != *name {
                    return Err("Dataset name must be trimmed".into());
                }
            }
            DatasetMutation::CreateEnvironment { name, .. } => {
                crate::workspaces::model::validate_workspace_name(name)?;
            }
            _ => {}
        }
        match change {
            DatasetMutation::CreateDataset { table_ids, .. }
            | DatasetMutation::UpdateDataset { table_ids, .. } => {
                unique_ids(table_ids)?;
                let status = self.catalog.get(workspace)?;
                let publication = status
                    .publication
                    .ok_or("Lake publication is unavailable")?;
                if table_ids
                    .iter()
                    .any(|id| !publication.tables.iter().any(|t| t.id == *id))
                {
                    return Err(
                        "Dataset contains a missing table or a table from another workspace".into(),
                    );
                }
            }
            DatasetMutation::CreateEnvironment { dataset_ids, .. }
            | DatasetMutation::UpdateEnvironment { dataset_ids, .. } => {
                unique_ids(dataset_ids)?;
                let datasets = self.repository.datasets(workspace)?;
                if dataset_ids
                    .iter()
                    .any(|id| !datasets.iter().any(|d| d.id == *id))
                {
                    return Err("Environment contains a missing dataset or a dataset from another workspace".into());
                }
            }
            DatasetMutation::DeleteDataset { id, .. } => {
                if self
                    .repository
                    .environments(workspace)?
                    .iter()
                    .any(|e| e.dataset_ids.contains(id))
                {
                    return Err(
                        "Remove the dataset from its query environments before deleting it".into(),
                    );
                }
            }
        }
        Ok(())
    }
    pub fn enqueue(&self, workspace: Uuid, change: DatasetMutation) -> Result<LocalTask, String> {
        self.validate(workspace, &change)?;
        self.tasks.enqueue(
            workspace,
            "dataset_change",
            serde_json::to_value(change).map_err(|e| e.to_string())?,
            RecoveryMode::RetrySafe,
            3,
            now_millis(),
        )
    }
    pub fn apply(
        &self,
        workspace: Uuid,
        task: Uuid,
        change: &DatasetMutation,
        cancellation: &Cancellation,
    ) -> Result<Value, String> {
        if let Some(receipt) = self.repository.receipt(workspace, task)? {
            return Ok(receipt);
        }
        self.validate(workspace, change)?;
        if cancellation.is_cancelled() {
            return Err("Dataset change cancelled".into());
        }
        self.repository.commit(workspace, task, change)
    }
}
