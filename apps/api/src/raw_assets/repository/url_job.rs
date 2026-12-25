use crate::raw_assets::url::model::{NewUrlImport, UrlImportIdentity, UrlImportJob};

#[derive(Debug, PartialEq, Eq)]
pub enum CreateUrlJobError {
    WorkspaceNotFound,
    Persistence,
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait UrlJobRepository: Send + Sync {
    async fn create_with_dispatch(
        &self,
        job: NewUrlImport,
    ) -> Result<UrlImportJob, CreateUrlJobError>;
    async fn find_url_job(
        &self,
        identity: UrlImportIdentity,
    ) -> Result<Option<UrlImportJob>, String>;
}

use uuid::Uuid;

pub struct UrlImportAttempt {
    pub candidate_id: Uuid,
    pub execution_url: String,
    pub file_name: Option<String>,
    pub max_bytes: i64,
}

pub struct UrlAssetFiles {
    pub file_name: String,
    pub original_path: String,
    pub files: Vec<(String, String, i64)>,
}

#[async_trait::async_trait]
pub trait UrlImportExecutionRepository: UrlJobRepository {
    async fn claim(
        &self,
        identity: UrlImportIdentity,
        attempt: u32,
    ) -> Result<Option<UrlImportAttempt>, String>;
    async fn progress(
        &self,
        identity: UrlImportIdentity,
        candidate_id: Uuid,
        bytes: i64,
        total: Option<i64>,
    ) -> Result<bool, String>;
    async fn publish(
        &self,
        identity: UrlImportIdentity,
        candidate_id: Uuid,
        asset: UrlAssetFiles,
    ) -> Result<bool, String>;
    async fn terminate(
        &self,
        identity: UrlImportIdentity,
        code: &'static str,
        message: &'static str,
        cancelled: bool,
        expected_attempt: Option<Uuid>,
    ) -> Result<(), String>;
    async fn reconcile_dispatch_failures(&self) -> Result<(), String>;
    async fn due_workflows(&self) -> Result<Vec<UrlImportIdentity>, String>;
    async fn expired_candidates(&self) -> Result<Vec<Uuid>, String>;
    async fn forget_candidate(&self, candidate_id: Uuid) -> Result<(), String>;
}
