use std::{
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use async_trait::async_trait;
use uuid::Uuid;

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
use crate::shared::storage::object_storage;

pub fn project_prefix(workspace_id: Uuid, project_id: Uuid) -> String {
    format!("dbt/projects/{workspace_id}/{project_id}")
}

pub fn revision_prefix(workspace_id: Uuid, project_id: Uuid, revision_id: Uuid) -> String {
    format!(
        "{}/revisions/{revision_id}",
        project_prefix(workspace_id, project_id)
    )
}

pub fn configured_store() -> Arc<dyn DbtProjectStore> {
    if object_storage::is_configured() {
        Arc::new(S3DbtProjectStore)
    } else {
        Arc::new(LocalDbtProjectStore::new("./data/env_storage/dbt"))
    }
}

fn validate_prefix(prefix: &str) -> Result<(), String> {
    let path = Path::new(prefix);
    if prefix.trim().is_empty()
        || path.is_absolute()
        || path.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err("Project storage prefix must be relative and cannot traverse".into());
    }
    Ok(())
}

fn validate_model_path(path: &str) -> Result<(), String> {
    let value = Path::new(path);
    if path.trim().is_empty()
        || value.is_absolute()
        || !path.ends_with(".sql")
        || value.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err("Model path must be a relative .sql path without traversal".into());
    }
    Ok(())
}

pub struct S3DbtProjectStore;

#[async_trait]
impl DbtProjectStore for S3DbtProjectStore {
    async fn put_model_sql(&self, prefix: &str, path: &str, sql: &str) -> Result<(), String> {
        validate_prefix(prefix)?;
        validate_model_path(path)?;
        object_storage::put_object(&format!("{prefix}/{path}"), sql.as_bytes()).await
    }
    async fn get_model_sql(&self, prefix: &str, path: &str) -> Result<String, String> {
        validate_prefix(prefix)?;
        validate_model_path(path)?;
        String::from_utf8(object_storage::get_object(&format!("{prefix}/{path}")).await?)
            .map_err(|_| "Stored model SQL is not valid UTF-8".into())
    }
    async fn delete_revision(&self, prefix: &str) -> Result<(), String> {
        validate_prefix(prefix)?;
        object_storage::delete_prefix(prefix).await
    }
    async fn delete_project(&self, prefix: &str) -> Result<(), String> {
        validate_prefix(prefix)?;
        object_storage::delete_prefix(prefix).await
    }
}

pub struct LocalDbtProjectStore {
    root: PathBuf,
}
impl LocalDbtProjectStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
    fn model_path(&self, prefix: &str, path: &str) -> Result<PathBuf, String> {
        validate_prefix(prefix)?;
        validate_model_path(path)?;
        Ok(self.root.join(prefix).join(path))
    }
    fn prefix_path(&self, prefix: &str) -> Result<PathBuf, String> {
        validate_prefix(prefix)?;
        Ok(self.root.join(prefix))
    }
}

#[async_trait]
impl DbtProjectStore for LocalDbtProjectStore {
    async fn put_model_sql(&self, prefix: &str, path: &str, sql: &str) -> Result<(), String> {
        let target = self.model_path(prefix, path)?;
        tokio::fs::create_dir_all(target.parent().ok_or("Invalid model path")?)
            .await
            .map_err(|error| error.to_string())?;
        tokio::fs::write(target, sql)
            .await
            .map_err(|error| error.to_string())
    }
    async fn get_model_sql(&self, prefix: &str, path: &str) -> Result<String, String> {
        tokio::fs::read_to_string(self.model_path(prefix, path)?)
            .await
            .map_err(|error| error.to_string())
    }
    async fn delete_revision(&self, prefix: &str) -> Result<(), String> {
        let path = self.prefix_path(prefix)?;
        if path.exists() {
            tokio::fs::remove_dir_all(path)
                .await
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }
    async fn delete_project(&self, prefix: &str) -> Result<(), String> {
        self.delete_revision(prefix).await
    }
}

#[cfg(test)]
mod tests {
    use super::{DbtProjectStore, LocalDbtProjectStore};

    #[tokio::test]
    async fn local_store_round_trips_and_purges_one_revision() {
        let root =
            std::env::temp_dir().join(format!("learnsql-dbt-store-{}", uuid::Uuid::new_v4()));
        let store = LocalDbtProjectStore::new(&root);
        store
            .put_model_sql("project/revisions/old", "models/orders.sql", "select 1")
            .await
            .unwrap();
        store
            .put_model_sql("project/revisions/current", "models/orders.sql", "select 2")
            .await
            .unwrap();
        assert_eq!(
            store
                .get_model_sql("project/revisions/current", "models/orders.sql")
                .await
                .unwrap(),
            "select 2"
        );
        store
            .delete_revision("project/revisions/old")
            .await
            .unwrap();
        assert!(store
            .get_model_sql("project/revisions/old", "models/orders.sql")
            .await
            .is_err());
        assert!(root.join("project/revisions/current").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn local_store_rejects_traversal() {
        let store = LocalDbtProjectStore::new(std::env::temp_dir());
        assert!(store
            .put_model_sql("project", "../outside.sql", "select 1")
            .await
            .is_err());
        assert!(store.delete_project("../outside").await.is_err());
    }
}
