use super::super::model::Dataset;
use uuid::Uuid;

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
