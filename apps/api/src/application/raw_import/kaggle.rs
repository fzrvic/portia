use std::sync::Arc;

use serde_json::Value;
use uuid::Uuid;

use crate::application::{
    ports::{
        import_progress::ImportProgress,
        raw::{RawRepository, RawStorageManager},
        raw_job::{KaggleImporter, RawJobRepository},
        task::TaskContext,
    },
    workload_limiter::LimitedWorkloadService,
};

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KaggleRawImportCommand {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub dataset_ref: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub max_bytes: u64,
}

impl std::fmt::Debug for KaggleRawImportCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KaggleRawImportCommand")
            .field("job_id", &self.job_id)
            .field("workspace_id", &self.workspace_id)
            .field("dataset_ref", &self.dataset_ref)
            .field("file_name", &self.file_name)
            .field("display_name", &self.display_name)
            .field("description", &self.description)
            .field("source_metadata", &"[REDACTED/SOURCE_METADATA]")
            .field("max_bytes", &self.max_bytes)
            .finish()
    }
}

impl KaggleRawImportCommand {
    pub fn new(
        job_id: Uuid,
        workspace_id: Uuid,
        dataset_ref: impl Into<String>,
        file_name: impl Into<String>,
        display_name: impl Into<String>,
        description: Option<String>,
        source_metadata: serde_json::Value,
        max_bytes: u64,
    ) -> Result<Self, String> {
        let dataset_ref = dataset_ref.into();
        let file_name = file_name.into();
        let display_name = display_name.into();

        if job_id.is_nil() {
            return Err("Job ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        if dataset_ref.trim().is_empty() {
            return Err("Dataset ref cannot be empty".to_string());
        }
        if file_name.trim().is_empty() {
            return Err("File name cannot be empty".to_string());
        }
        if display_name.trim().is_empty() {
            return Err("Display name cannot be empty".to_string());
        }
        if let Some(obj) = source_metadata.as_object() {
            for key in obj.keys() {
                let lower = key.to_ascii_lowercase();
                if lower.contains("secret") || lower.contains("token") || lower.contains("password") || (lower.contains("key") && lower != "dataset_ref") {
                    return Err(format!("Credential-bearing field '{key}' forbidden in command payload"));
                }
            }
        }

        Ok(Self {
            job_id,
            workspace_id,
            dataset_ref,
            file_name,
            display_name,
            description,
            source_metadata,
            max_bytes,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KaggleRawImportResult {
    pub job_id: Uuid,
    pub raw_asset_id: Uuid,
    pub files_imported: usize,
}

#[derive(Clone)]
pub struct KaggleRawImportService {
    jobs: Arc<dyn RawJobRepository>,
    raw: Arc<dyn RawRepository>,
    storage: Arc<dyn RawStorageManager>,
    importer: Arc<dyn KaggleImporter>,
    workload: LimitedWorkloadService,
}

struct KaggleProgress {
    jobs: Arc<dyn RawJobRepository>,
    job_id: Uuid,
}

#[async_trait::async_trait]
impl ImportProgress for KaggleProgress {
    async fn report(&self, bytes_downloaded: i64) -> Result<(), String> {
        self.jobs
            .update_kaggle_import_progress(self.job_id, bytes_downloaded)
            .await
    }
}

impl KaggleRawImportService {
    pub fn new(
        jobs: Arc<dyn RawJobRepository>,
        raw: Arc<dyn RawRepository>,
        storage: Arc<dyn RawStorageManager>,
        importer: Arc<dyn KaggleImporter>,
        workload: LimitedWorkloadService,
    ) -> Self {
        Self {
            jobs,
            raw,
            storage,
            importer,
            workload,
        }
    }

    pub async fn run(
        &self,
        job_id: Uuid,
        context: &dyn TaskContext,
    ) -> Result<KaggleRawImportResult, String> {
        let _permit = self.workload.acquire().await?;
        match self.run_inner(job_id, context).await {
            Ok(result) => Ok(result),
            Err(error) => {
                let _ = self.jobs.fail_kaggle_import_job(job_id, &error).await;
                Err(error)
            }
        }
    }

    pub async fn run_command(
        &self,
        command: KaggleRawImportCommand,
        context: &dyn TaskContext,
    ) -> Result<KaggleRawImportResult, String> {
        let _permit = self.workload.acquire().await?;
        match self.run_command_inner(command.clone(), context).await {
            Ok(result) => Ok(result),
            Err(error) => {
                let _ = self.jobs.fail_kaggle_import_job(command.job_id, &error).await;
                Err(error)
            }
        }
    }

    async fn run_command_inner(
        &self,
        command: KaggleRawImportCommand,
        context: &dyn TaskContext,
    ) -> Result<KaggleRawImportResult, String> {
        let job_id = command.job_id;
        if context.is_cancelled() {
            return Err("Kaggle dataset import cancelled".to_string());
        }
        if let Ok(Some((raw_asset_id, files_imported))) = self.jobs.get_imported_file_count(job_id).await {
            return Ok(KaggleRawImportResult {
                job_id,
                raw_asset_id,
                files_imported,
            });
        }
        let _ = self.jobs.start_kaggle_import_job(job_id).await;
        context.heartbeat();
        let raw_asset_id = Uuid::new_v4();
        let original = self.storage.original_path(raw_asset_id, &command.file_name)?;
        let progress = KaggleProgress {
            jobs: self.jobs.clone(),
            job_id,
        };
        self.importer
            .download(
                &command.dataset_ref,
                &command.file_name,
                &original,
                command.max_bytes,
                &progress,
            )
            .await?;
        if context.is_cancelled() {
            let _ = self.storage.remove_asset_dir(raw_asset_id).await;
            return Err("Kaggle dataset import cancelled".to_string());
        }
        let result = async {
            let archive = self.storage.is_archive(&original).await?;
            self.storage.unpack_or_copy(raw_asset_id, &original).await?;
            let files = self.storage.discover_files(raw_asset_id).await?;
            if files.is_empty() {
                return Err(
                    "No supported data files (CSV, Parquet, JSONL, SQLite) found in Kaggle asset"
                        .to_string(),
                );
            }
            let mut source_metadata = command.source_metadata.clone();
            if archive {
                source_metadata["archive"] = Value::Bool(true);
            }
            self.raw
                .create_raw_asset(
                    raw_asset_id,
                    command.workspace_id,
                    command.display_name.clone(),
                    command.description.clone(),
                    "KAGGLE",
                    original.to_string_lossy().to_string(),
                    source_metadata.clone(),
                    files,
                )
                .await?;
            self.storage.upload_asset(raw_asset_id).await?;
            self.storage.remove_asset_dir(raw_asset_id).await?;
            self.jobs
                .complete_kaggle_import_job(job_id, raw_asset_id, source_metadata)
                .await?;
            let (_, files_imported) = self
                .jobs
                .get_imported_file_count(job_id)
                .await?
                .ok_or_else(|| "Kaggle dataset import job not found".to_string())?;
            Ok(KaggleRawImportResult {
                job_id,
                raw_asset_id,
                files_imported,
            })
        }
        .await;
        if result.is_err() {
            let _ = self
                .raw
                .delete_raw_asset(command.workspace_id, raw_asset_id)
                .await;
            let _ = self.storage.delete_asset(raw_asset_id).await;
            let _ = self.storage.remove_asset_dir(raw_asset_id).await;
        }
        result
    }

    async fn run_inner(
        &self,
        job_id: Uuid,
        context: &dyn TaskContext,
    ) -> Result<KaggleRawImportResult, String> {
        if context.is_cancelled() {
            return Err("Kaggle dataset import cancelled".to_string());
        }
        let Some(job) = self.jobs.start_kaggle_import_job(job_id).await? else {
            let (raw_asset_id, files_imported) =
                self.jobs
                    .get_imported_file_count(job_id)
                    .await?
                    .ok_or_else(|| "Kaggle dataset import job not found".to_string())?;
            return Ok(KaggleRawImportResult {
                job_id,
                raw_asset_id,
                files_imported,
            });
        };
        context.heartbeat();
        let raw_asset_id = Uuid::new_v4();
        let original = self.storage.original_path(raw_asset_id, &job.file_name)?;
        let progress = KaggleProgress {
            jobs: self.jobs.clone(),
            job_id,
        };
        self.importer
            .download(
                &job.dataset_ref,
                &job.file_name,
                &original,
                job.max_bytes as u64,
                &progress,
            )
            .await?;
        if context.is_cancelled() {
            let _ = self.storage.remove_asset_dir(raw_asset_id).await;
            return Err("Kaggle dataset import cancelled".to_string());
        }
        let result = async {
            let archive = self.storage.is_archive(&original).await?;
            self.storage.unpack_or_copy(raw_asset_id, &original).await?;
            let files = self.storage.discover_files(raw_asset_id).await?;
            if files.is_empty() {
                return Err(
                    "No supported data files (CSV, Parquet, JSONL, SQLite) found in Kaggle asset"
                        .to_string(),
                );
            }
            let mut source_metadata = job.source_metadata.clone();
            if archive {
                source_metadata["archive"] = Value::Bool(true);
            }
            self.raw
                .create_raw_asset(
                    raw_asset_id,
                    job.workspace_id,
                    job.display_name.clone(),
                    job.description.clone(),
                    "KAGGLE",
                    original.to_string_lossy().to_string(),
                    source_metadata.clone(),
                    files,
                )
                .await?;
            self.storage.upload_asset(raw_asset_id).await?;
            self.storage.remove_asset_dir(raw_asset_id).await?;
            self.jobs
                .complete_kaggle_import_job(job.id, raw_asset_id, source_metadata)
                .await?;
            let (_, files_imported) = self
                .jobs
                .get_imported_file_count(job_id)
                .await?
                .ok_or_else(|| "Kaggle dataset import job not found".to_string())?;
            Ok(KaggleRawImportResult {
                job_id,
                raw_asset_id,
                files_imported,
            })
        }
        .await;
        if result.is_err() {
            let _ = self
                .raw
                .delete_raw_asset(job.workspace_id, raw_asset_id)
                .await;
            let _ = self.storage.delete_asset(raw_asset_id).await;
            let _ = self.storage.remove_asset_dir(raw_asset_id).await;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::PathBuf, sync::Arc};

    use chrono::Utc;
    use serde_json::json;
    use uuid::Uuid;

    use crate::application::{
        ports::{
            raw::{MockRawRepository, MockRawStorageManager},
            raw_job::{DatasetImportJobRecord, MockKaggleImporter, MockRawJobRepository},
            task::{TaskContext, UncancellableTask},
            workload_limiter::{WorkloadClass, WorkloadLimiter, WorkloadPermit},
        },
        workload_limiter::LimitedWorkloadService,
    };

    use super::KaggleRawImportService;

    struct Permit;
    impl WorkloadPermit for Permit {}
    struct Unlimited;
    #[async_trait::async_trait]
    impl WorkloadLimiter for Unlimited {
        async fn acquire(&self, _: WorkloadClass) -> Result<Box<dyn WorkloadPermit>, String> {
            Ok(Box::new(Permit))
        }
    }
    struct CancelledTask;
    impl TaskContext for CancelledTask {
        fn is_cancelled(&self) -> bool {
            true
        }
        fn heartbeat(&self) {}
    }

    fn job(job_id: Uuid) -> DatasetImportJobRecord {
        DatasetImportJobRecord {
            id: job_id,
            workspace_id: Uuid::new_v4(),
            raw_asset_id: None,
            status: "RUNNING".into(),
            dataset_ref: "owner/orders".into(),
            file_name: "orders.csv".into(),
            display_name: "Orders".into(),
            description: None,
            source_metadata: json!({"provider":"kaggle"}),
            bytes_downloaded: 0,
            max_bytes: 1024,
            terms_acknowledged_at: Utc::now(),
            error_message: None,
            created_at: Utc::now(),
            started_at: Some(Utc::now()),
            completed_at: None,
        }
    }

    fn service(
        jobs: MockRawJobRepository,
        raw: MockRawRepository,
        storage: MockRawStorageManager,
        importer: MockKaggleImporter,
    ) -> KaggleRawImportService {
        KaggleRawImportService::new(
            Arc::new(jobs),
            Arc::new(raw),
            Arc::new(storage),
            Arc::new(importer),
            LimitedWorkloadService::new(Arc::new(Unlimited), WorkloadClass::ExternalRawImport),
        )
    }

    #[tokio::test]
    async fn rejects_cancelled_imports_before_provider_work() {
        let mut jobs = MockRawJobRepository::new();
        jobs.expect_fail_kaggle_import_job()
            .returning(|_, _| Box::pin(async { Ok(()) }));
        let error = service(
            jobs,
            MockRawRepository::new(),
            MockRawStorageManager::new(),
            MockKaggleImporter::new(),
        )
        .run(Uuid::new_v4(), &CancelledTask)
        .await
        .unwrap_err();
        assert_eq!(error, "Kaggle dataset import cancelled");
    }

    #[tokio::test]
    async fn records_provider_failures_on_the_durable_job() {
        let job_id = Uuid::new_v4();
        let record = job(job_id);
        let mut jobs = MockRawJobRepository::new();
        jobs.expect_start_kaggle_import_job().returning(move |_| {
            let record = record.clone();
            Box::pin(async move { Ok(Some(record)) })
        });
        jobs.expect_fail_kaggle_import_job()
            .returning(|_, _| Box::pin(async { Ok(()) }));
        let mut storage = MockRawStorageManager::new();
        storage
            .expect_original_path()
            .returning(|_, _| Ok(PathBuf::from("/tmp/orders.csv")));
        let mut importer = MockKaggleImporter::new();
        importer
            .expect_download()
            .returning(|_, _, _, _, _| Box::pin(async { Err("provider unavailable".into()) }));
        let error = service(jobs, MockRawRepository::new(), storage, importer)
            .run(job_id, &UncancellableTask)
            .await
            .unwrap_err();
        assert_eq!(error, "provider unavailable");
    }

    #[tokio::test]
    async fn reports_a_missing_durable_job() {
        let job_id = Uuid::new_v4();
        let mut jobs = MockRawJobRepository::new();
        jobs.expect_start_kaggle_import_job()
            .returning(|_| Box::pin(async { Ok(None) }));
        jobs.expect_get_imported_file_count()
            .returning(|_| Box::pin(async { Ok(None) }));
        jobs.expect_fail_kaggle_import_job()
            .returning(|_, _| Box::pin(async { Ok(()) }));
        let error = service(
            jobs,
            MockRawRepository::new(),
            MockRawStorageManager::new(),
            MockKaggleImporter::new(),
        )
        .run(job_id, &UncancellableTask)
        .await
        .unwrap_err();
        assert_eq!(error, "Kaggle dataset import job not found");
    }

    #[tokio::test]
    async fn recovers_the_durable_import_result() {
        let job_id = Uuid::new_v4();
        let asset_id = Uuid::new_v4();
        let mut jobs = MockRawJobRepository::new();
        jobs.expect_start_kaggle_import_job()
            .returning(|_| Box::pin(async { Ok(None) }));
        jobs.expect_get_imported_file_count()
            .returning(move |_| Box::pin(async move { Ok(Some((asset_id, 2))) }));
        let result = service(
            jobs,
            MockRawRepository::new(),
            MockRawStorageManager::new(),
            MockKaggleImporter::new(),
        )
        .run(job_id, &UncancellableTask)
        .await
        .unwrap();
        assert_eq!(
            (result.job_id, result.raw_asset_id, result.files_imported),
            (job_id, asset_id, 2)
        );
    }

    #[tokio::test]
    async fn compensates_storage_when_post_download_processing_fails() {
        let job_id = Uuid::new_v4();
        let record = job(job_id);
        let workspace_id = record.workspace_id;
        let mut jobs = MockRawJobRepository::new();
        jobs.expect_start_kaggle_import_job().returning(move |_| {
            let record = record.clone();
            Box::pin(async move { Ok(Some(record)) })
        });
        jobs.expect_fail_kaggle_import_job()
            .returning(|_, _| Box::pin(async { Ok(()) }));
        let mut storage = MockRawStorageManager::new();
        storage
            .expect_original_path()
            .returning(|_, _| Ok(PathBuf::from("/tmp/orders.csv")));
        storage
            .expect_is_archive()
            .returning(|_| Box::pin(async { Err("invalid download".into()) }));
        storage
            .expect_delete_asset()
            .returning(|_| Box::pin(async { Ok(()) }));
        storage
            .expect_remove_asset_dir()
            .returning(|_| Box::pin(async { Ok(()) }));
        let mut raw = MockRawRepository::new();
        raw.expect_delete_raw_asset()
            .withf(move |workspace, _| *workspace == workspace_id)
            .returning(|_, _| Box::pin(async { Ok(Ok(())) }));
        let mut importer = MockKaggleImporter::new();
        importer
            .expect_download()
            .returning(|_, _, _, _, _| Box::pin(async { Ok(()) }));
        let error = service(jobs, raw, storage, importer)
            .run(job_id, &UncancellableTask)
            .await
            .unwrap_err();
        assert_eq!(error, "invalid download");
    }

    #[test]
    fn kaggle_command_redacts_debug_and_rejects_credentials() {
        let job_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();

        let valid = KaggleRawImportCommand::new(
            job_id,
            ws_id,
            "owner/dataset",
            "data.csv",
            "Data",
            None,
            serde_json::json!({"provider": "kaggle"}),
            1024,
        );
        assert!(valid.is_ok());
        let cmd = valid.unwrap();
        let debug_str = format!("{:?}", cmd);
        assert!(debug_str.contains("[REDACTED/SOURCE_METADATA]"));

        // Reject secrets
        let secret_cmd = KaggleRawImportCommand::new(
            job_id,
            ws_id,
            "owner/dataset",
            "data.csv",
            "Data",
            None,
            serde_json::json!({"api_token": "secret123"}),
            1024,
        );
        assert!(secret_cmd.is_err());

        let pwd_cmd = KaggleRawImportCommand::new(
            job_id,
            ws_id,
            "owner/dataset",
            "data.csv",
            "Data",
            None,
            serde_json::json!({"password": "secret123"}),
            1024,
        );
        assert!(pwd_cmd.is_err());

        // Reject empty or nil fields
        assert!(KaggleRawImportCommand::new(Uuid::nil(), ws_id, "ref", "file", "name", None, serde_json::json!({}), 1024).is_err());
        assert!(KaggleRawImportCommand::new(job_id, Uuid::nil(), "ref", "file", "name", None, serde_json::json!({}), 1024).is_err());
        assert!(KaggleRawImportCommand::new(job_id, ws_id, "", "file", "name", None, serde_json::json!({}), 1024).is_err());
        assert!(KaggleRawImportCommand::new(job_id, ws_id, "ref", "", "name", None, serde_json::json!({}), 1024).is_err());
        assert!(KaggleRawImportCommand::new(job_id, ws_id, "ref", "file", "", None, serde_json::json!({}), 1024).is_err());
    }
}
