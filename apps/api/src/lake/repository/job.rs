use super::super::model::LakeImportJob;
use std::collections::HashMap;
use uuid::Uuid;

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait LakeJobRepository: Send + Sync {
    async fn create_lake_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        workflow_id: String,
        raw_file_ids: Vec<Uuid>,
        table_names: HashMap<Uuid, String>,
    ) -> Result<LakeImportJob, String>;
    async fn fail_lake_import_job(&self, id: Uuid, error: &str) -> Result<(), String>;
    async fn get_lake_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, String>;
    async fn start_lake_import_job(&self, job_id: Uuid) -> Result<Option<LakeImportJob>, String>;
    async fn complete_lake_import_job(
        &self,
        id: Uuid,
        created_table_ids: &[Uuid],
    ) -> Result<(), String>;
    async fn find_lake_import_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, String>;
}
