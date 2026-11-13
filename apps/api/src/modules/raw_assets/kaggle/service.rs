use std::sync::Arc;


use uuid::Uuid;

use crate::modules::raw_assets::{
    KaggleImportJob as DatasetImportJob, KaggleSearchResult, RawRepository,
};
use crate::shared::temporal::WorkflowDispatchOutboxRepository;

pub use crate::modules::raw_assets::{
    KaggleRemoteFile as KaggleFileRecord, KaggleSearchResult as KaggleSearchResultRecord,
};


pub use super::client::*;
#[derive(Clone)]
pub struct KaggleImportManager {
    jobs: Arc<dyn crate::modules::raw_assets::RawJobRepository>,
    raw_repo: Arc<dyn RawRepository>,
    client: Option<Arc<dyn KaggleSubmissionClient>>,
    max_bytes: u64,
    workflow_outbox: Option<std::sync::Arc<dyn WorkflowDispatchOutboxRepository>>,
}

impl KaggleImportManager {
    pub fn new(
        jobs: Arc<dyn crate::modules::raw_assets::RawJobRepository>,
        raw_repo: Arc<dyn RawRepository>,
    ) -> Self {
        Self {
            jobs,
            raw_repo,
            client: KaggleClient::from_env()
                .map(|c| Arc::new(c) as Arc<dyn KaggleSubmissionClient>),
            max_bytes: configured_max_bytes(),
            workflow_outbox: None,
        }
    }

    pub fn with_client(mut self, client: Option<Arc<dyn KaggleSubmissionClient>>) -> Self {
        self.client = client;
        self
    }
    pub fn with_workflow_outbox(
        mut self,
        outbox: std::sync::Arc<dyn WorkflowDispatchOutboxRepository>,
    ) -> Self {
        self.workflow_outbox = Some(outbox);
        self
    }

    pub fn configured(&self) -> bool {
        self.client.is_some()
    }

    pub async fn search(&self, title: &str) -> Result<Vec<KaggleSearchResult>, String> {
        self.client()?.search(title).await
    }

    pub async fn submit(
        &self,
        workspace_id: Uuid,
        dataset_ref: String,
        file_name: String,
        display_name: String,
        description: Option<String>,
    ) -> Result<DatasetImportJob, String> {
        let asset = self.client()?.asset(&dataset_ref, &file_name).await?;
        let source_key = source_key(&asset.result.dataset_ref, &asset.file.name);
        self.ensure_source_not_imported(workspace_id, &source_key)
            .await?;

        let metadata = source_metadata(&asset, &source_key);
        let raw_job_repo = &self.jobs;

        let job = raw_job_repo
            .create_kaggle_import_job(
                Uuid::new_v4(),
                workspace_id,
                &asset.result.dataset_ref,
                &asset.file.name,
                &display_name,
                description.as_deref(),
                metadata,
                self.max_bytes as i64,
            )
            .await
            .map_err(|error| error.to_string())?;

        if let Some(outbox) = &self.workflow_outbox {
            let command = crate::shared::temporal::commands::KaggleRawImportCommand::new(
                job.id,
                workspace_id,
                &job.dataset_ref,
                &job.file_name,
                &job.display_name,
                job.description.clone(),
                job.source_metadata.clone(),
                job.max_bytes as u64,
            )?;
            let workflow_id =
                crate::shared::temporal::task_identity::DurableTaskKind::KaggleRawImport
                    .format_workflow_id(job.id);
            let dispatch_envelope =
                crate::shared::temporal::task_dispatch::WorkflowDispatchEnvelope::from_command(
                    crate::shared::temporal::task_identity::DurableTaskKind::KaggleRawImport,
                    job.id,
                    workspace_id,
                    workflow_id,
                    &command,
                )?;
            if let Err(error) = outbox.enqueue(&dispatch_envelope).await {
                let _ = raw_job_repo.fail_kaggle_import_job(job.id, &error).await;
                return Err(error);
            }
        }

        Ok(job)
    }

    pub async fn get(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<DatasetImportJob>, String> {
        let raw_job_repo = &self.jobs;

        raw_job_repo
            .get_kaggle_import_job(workspace_id, job_id)
            .await
    }

    pub async fn fail(&self, job_id: Uuid, error: &str) -> Result<(), String> {
        let raw_job_repo = &self.jobs;

        raw_job_repo.fail_kaggle_import_job(job_id, error).await
    }

    pub async fn recover(&self) -> Result<usize, sqlx::Error> {
        Ok(0)
    }

    async fn ensure_source_not_imported(
        &self,
        workspace_id: Uuid,
        source_key: &str,
    ) -> Result<(), String> {
        if self
            .raw_repo
            .has_source_key(workspace_id, source_key)
            .await?
        {
            return Err("This Kaggle file is already in the repository".to_string());
        }
        Ok(())
    }

    fn client(&self) -> Result<&dyn KaggleSubmissionClient, String> {
        self.client.as_deref().ok_or_else(|| {
            "Kaggle import is not configured. Set KAGGLE_API_TOKEN on the API container."
                .to_string()
        })
    }
}

#[cfg(test)]

mod tests {
    use super::{
        importable_files, is_importable_name, is_zip_download, source_key, validate_dataset_ref,
        KaggleImportManager,
    };
    use crate::modules::raw_assets::repository::MockRawRepository;
    use serde_json::json;
    use sqlx::postgres::PgPoolOptions;
    use std::io::Write;
    use std::sync::Arc;
    use uuid::Uuid;

    fn manager(raw_repo: MockRawRepository) -> KaggleImportManager {
        KaggleImportManager::new(
            Arc::new(crate::modules::raw_assets::PostgresRawJobRepository::new(
                PgPoolOptions::new()
                    .connect_lazy(
                        "postgres://learnsql:learnsql_password@localhost:5432/learnsql_db",
                    )
                    .unwrap(),
            )),
            Arc::new(raw_repo),
        )
    }

    #[tokio::test]
    async fn rejects_an_existing_kaggle_source_key() {
        let workspace_id = Uuid::new_v4();
        let mut raw_repo = MockRawRepository::new();
        raw_repo
            .expect_has_source_key()
            .with(
                mockall::predicate::eq(workspace_id),
                mockall::predicate::eq("kaggle:owner/data:data.csv"),
            )
            .returning(|_, _| Box::pin(async { Ok(true) }));

        let error = manager(raw_repo)
            .ensure_source_not_imported(workspace_id, "kaggle:owner/data:data.csv")
            .await
            .unwrap_err();

        assert_eq!(error, "This Kaggle file is already in the repository");
    }

    #[tokio::test]
    async fn propagates_kaggle_source_key_lookup_failure() {
        let mut raw_repo = MockRawRepository::new();
        raw_repo
            .expect_has_source_key()
            .returning(|_, _| Box::pin(async { Err("raw lookup failed".to_string()) }));

        let error = manager(raw_repo)
            .ensure_source_not_imported(Uuid::new_v4(), "kaggle:owner/data:data.csv")
            .await
            .unwrap_err();

        assert_eq!(error, "raw lookup failed");
    }

    #[test]
    fn accepts_broad_dataset_file_formats_and_safe_refs() {
        assert!(is_importable_name("analytics.SQLITE3"));
        assert!(is_importable_name("data.db"));
        assert!(is_importable_name("archive.zip"));
        assert!(is_importable_name("data.csv"));
        assert!(is_importable_name("transactions.parquet"));
        assert!(is_importable_name("events.jsonl"));
        assert!(validate_dataset_ref("owner/data-set_1").is_ok());
        assert!(validate_dataset_ref("owner/data/extra").is_err());
        assert_eq!(
            source_key("owner/data", "data.db"),
            "kaggle:owner/data:data.db"
        );
    }

    #[test]
    fn detects_zip_downloads_by_contents() {
        let directory =
            std::env::temp_dir().join(format!("learnsql-kaggle-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let archive_path = directory.join("database.sqlite");
        let sqlite_path = directory.join("database.zip");
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&archive_path).unwrap());
        writer
            .start_file("database.sqlite", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"SQLite format 3\0").unwrap();
        writer.finish().unwrap();
        std::fs::write(&sqlite_path, b"SQLite format 3\0").unwrap();
        assert!(is_zip_download(&archive_path).unwrap());
        assert!(!is_zip_download(&sqlite_path).unwrap());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn reads_importable_files_from_kaggles_file_listing() {
        let files = importable_files(&json!({
            "datasetFiles": [
                {"name": "database.sqlite", "totalBytes": 42},
                {"name": "archive.zip", "totalBytes": 84},
                {"name": "notes.csv", "totalBytes": 21},
                {"name": "metrics.parquet", "totalBytes": 105}
            ]
        }));
        assert_eq!(files.len(), 4);
        assert_eq!(files[0].name, "database.sqlite");
        assert_eq!(files[0].size_bytes, Some(42));
        assert_eq!(files[1].name, "archive.zip");
        assert_eq!(files[2].name, "notes.csv");
        assert_eq!(files[3].name, "metrics.parquet");
    }
}

#[cfg(test)]
mod injected_client_tests {
    use super::*;
    #[tokio::test]
    async fn search_propagates_injected_provider_failure() {
        let jobs = Arc::new(crate::modules::raw_assets::repository::MockRawJobRepository::new());
        let raw = Arc::new(crate::modules::raw_assets::repository::MockRawRepository::new());
        let mut client = super::super::client::MockKaggleSubmissionClient::new();
        client
            .expect_search()
            .with(mockall::predicate::eq("orders"))
            .once()
            .returning(|_| Box::pin(async { Err("provider unavailable".into()) }));
        let manager = KaggleImportManager::new(jobs, raw).with_client(Some(Arc::new(client)));
        assert_eq!(
            manager.search("orders").await.unwrap_err(),
            "provider unavailable"
        );
    }
}
