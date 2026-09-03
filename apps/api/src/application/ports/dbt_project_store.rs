use async_trait::async_trait;

#[async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait DbtProjectStore: Send + Sync {
    async fn put_model_sql(
        &self,
        revision_prefix: &str,
        path: &str,
        sql: &str,
    ) -> Result<(), String>;
    async fn get_model_sql(&self, revision_prefix: &str, path: &str) -> Result<String, String>;
    async fn delete_revision(&self, revision_prefix: &str) -> Result<(), String>;
    async fn delete_project(&self, project_prefix: &str) -> Result<(), String>;
}
