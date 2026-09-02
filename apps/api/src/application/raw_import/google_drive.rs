use std::sync::Arc;

use serde_json::Value;
use uuid::Uuid;

use crate::application::{
    ports::{
        google_drive_job::{GoogleDriveImporter, GoogleDriveJobRepository},
        import_progress::ImportProgress,
        raw::{RawRepository, RawStorageManager},
        task::TaskContext,
    },
    workload_limiter::LimitedWorkloadService,
};

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GoogleDriveRawImportCommand {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub file_id: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub max_bytes: u64,
}

impl std::fmt::Debug for GoogleDriveRawImportCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleDriveRawImportCommand")
            .field("job_id", &self.job_id)
            .field("workspace_id", &self.workspace_id)
            .field("file_id", &self.file_id)
            .field("file_name", &self.file_name)
            .field("display_name", &self.display_name)
            .field("description", &self.description)
            .field("source_metadata", &"[REDACTED/SOURCE_METADATA]")
            .field("max_bytes", &self.max_bytes)
            .finish()
    }
}

impl GoogleDriveRawImportCommand {
    pub fn new(
        job_id: Uuid,
        workspace_id: Uuid,
        file_id: impl Into<String>,
        file_name: impl Into<String>,
        display_name: impl Into<String>,
        description: Option<String>,
        source_metadata: serde_json::Value,
        max_bytes: u64,
    ) -> Result<Self, String> {
        let file_id = file_id.into();
        let file_name = file_name.into();
        let display_name = display_name.into();

        if job_id.is_nil() {
            return Err("Job ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        if file_id.trim().is_empty() {
            return Err("File ID cannot be empty".to_string());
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
                if lower.contains("secret") || lower.contains("token") || lower.contains("password") {
                    return Err(format!("Credential-bearing field '{key}' forbidden in command payload"));
                }
            }
        }

        Ok(Self {
            job_id,
            workspace_id,
            file_id,
            file_name,
            display_name,
            description,
            source_metadata,
            max_bytes,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoogleDriveRawImportResult {
    pub job_id: Uuid,
    pub raw_asset_id: Uuid,
    pub files_imported: usize,
}

#[derive(Clone)]
pub struct GoogleDriveRawImportService {
    jobs: Arc<dyn GoogleDriveJobRepository>,
    raw: Arc<dyn RawRepository>,
    storage: Arc<dyn RawStorageManager>,
    importer: Arc<dyn GoogleDriveImporter>,
    workload: LimitedWorkloadService,
}

struct GoogleDriveProgress {
    jobs: Arc<dyn GoogleDriveJobRepository>,
    job_id: Uuid,
}

#[async_trait::async_trait]
impl ImportProgress for GoogleDriveProgress {
    async fn report(&self, bytes_downloaded: i64) -> Result<(), String> {
        self.jobs
            .update_google_drive_import_progress(self.job_id, bytes_downloaded)
            .await
    }
}

impl GoogleDriveRawImportService {
    pub fn new(
        jobs: Arc<dyn GoogleDriveJobRepository>,
        raw: Arc<dyn RawRepository>,
        storage: Arc<dyn RawStorageManager>,
        importer: Arc<dyn GoogleDriveImporter>,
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
    ) -> Result<GoogleDriveRawImportResult, String> {
        let _permit = self.workload.acquire().await?;
        match self.run_inner(job_id, context).await {
            Ok(result) => Ok(result),
            Err(error) => {
                let _ = self.jobs.fail_google_drive_import_job(job_id, &error).await;
                Err(error)
            }
        }
    }

    pub async fn run_command(
        &self,
        command: GoogleDriveRawImportCommand,
        context: &dyn TaskContext,
    ) -> Result<GoogleDriveRawImportResult, String> {
        let _permit = self.workload.acquire().await?;
        match self.run_command_inner(command.clone(), context).await {
            Ok(result) => Ok(result),
            Err(error) => {
                let _ = self.jobs.fail_google_drive_import_job(command.job_id, &error).await;
                Err(error)
            }
        }
    }

    async fn run_command_inner(
        &self,
        command: GoogleDriveRawImportCommand,
        context: &dyn TaskContext,
    ) -> Result<GoogleDriveRawImportResult, String> {
        let job_id = command.job_id;
        if context.is_cancelled() {
            return Err("Google Drive import cancelled".to_string());
        }
        if let Ok(Some((raw_asset_id, files_imported))) = self.jobs.get_imported_file_count(job_id).await {
            return Ok(GoogleDriveRawImportResult {
                job_id,
                raw_asset_id,
                files_imported,
            });
        }
        let _ = self.jobs.start_google_drive_import_job(job_id).await;
        context.heartbeat();
        let raw_asset_id = Uuid::new_v4();
        let original = self.storage.original_path(raw_asset_id, &command.file_name)?;
        let progress = GoogleDriveProgress {
            jobs: self.jobs.clone(),
            job_id,
        };
        self.importer
            .download(&command.file_id, &original, command.max_bytes, &progress)
            .await?;
        if context.is_cancelled() {
            let _ = self.storage.remove_asset_dir(raw_asset_id).await;
            return Err("Google Drive import cancelled".to_string());
        }
        let result = async {
            let archive = self.storage.is_archive(&original).await?;
            self.storage.unpack_or_copy(raw_asset_id, &original).await?;
            let files = self.storage.discover_files(raw_asset_id).await?;
            if files.is_empty() {
                return Err("No supported data files (CSV, Parquet, JSONL, SQLite) found in Google Drive asset".to_string());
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
                    "GOOGLE_DRIVE",
                    original.to_string_lossy().to_string(),
                    source_metadata.clone(),
                    files,
                )
                .await?;
            self.storage.upload_asset(raw_asset_id).await?;
            self.storage.remove_asset_dir(raw_asset_id).await?;
            self.jobs
                .complete_google_drive_import_job(job_id, raw_asset_id, source_metadata)
                .await?;
            let (_, files_imported) = self
                .jobs
                .get_imported_file_count(job_id)
                .await?
                .ok_or_else(|| "Google Drive import job not found".to_string())?;
            Ok(GoogleDriveRawImportResult {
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
    ) -> Result<GoogleDriveRawImportResult, String> {
        if context.is_cancelled() {
            return Err("Google Drive import cancelled".to_string());
        }
        let Some(job) = self.jobs.start_google_drive_import_job(job_id).await? else {
            let (raw_asset_id, files_imported) =
                self.jobs
                    .get_imported_file_count(job_id)
                    .await?
                    .ok_or_else(|| "Google Drive import job not found".to_string())?;
            return Ok(GoogleDriveRawImportResult {
                job_id,
                raw_asset_id,
                files_imported,
            });
        };
        context.heartbeat();
        let raw_asset_id = Uuid::new_v4();
        let original = self.storage.original_path(raw_asset_id, &job.file_name)?;
        let progress = GoogleDriveProgress {
            jobs: self.jobs.clone(),
            job_id,
        };
        self.importer
            .download(&job.file_id, &original, job.max_bytes as u64, &progress)
            .await?;
        if context.is_cancelled() {
            let _ = self.storage.remove_asset_dir(raw_asset_id).await;
            return Err("Google Drive import cancelled".to_string());
        }
        let result = async {
            let archive = self.storage.is_archive(&original).await?;
            self.storage.unpack_or_copy(raw_asset_id, &original).await?;
            let files = self.storage.discover_files(raw_asset_id).await?;
            if files.is_empty() { return Err("No supported data files (CSV, Parquet, JSONL, SQLite) found in Google Drive asset".to_string()); }
            let mut source_metadata = job.source_metadata.clone();
            if archive { source_metadata["archive"] = Value::Bool(true); }
            self.raw.create_raw_asset(raw_asset_id, job.workspace_id, job.display_name.clone(), job.description.clone(), "GOOGLE_DRIVE", original.to_string_lossy().to_string(), source_metadata.clone(), files).await?;
            self.storage.upload_asset(raw_asset_id).await?;
            self.storage.remove_asset_dir(raw_asset_id).await?;
            self.jobs.complete_google_drive_import_job(job.id, raw_asset_id, source_metadata).await?;
            let (_, files_imported) = self.jobs.get_imported_file_count(job_id).await?
                .ok_or_else(|| "Google Drive import job not found".to_string())?;
            Ok(GoogleDriveRawImportResult { job_id, raw_asset_id, files_imported })
        }.await;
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
            google_drive_job::{
                GoogleDriveImportJobRecord, MockGoogleDriveImporter, MockGoogleDriveJobRepository,
            },
            raw::{MockRawRepository, MockRawStorageManager},
            task::{TaskContext, UncancellableTask},
            workload_limiter::{WorkloadClass, WorkloadLimiter, WorkloadPermit},
        },
        workload_limiter::LimitedWorkloadService,
    };

    use super::GoogleDriveRawImportService;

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

    fn job(job_id: Uuid) -> GoogleDriveImportJobRecord {
        GoogleDriveImportJobRecord {
            id: job_id,
            workspace_id: Uuid::new_v4(),
            raw_asset_id: None,
            status: "RUNNING".into(),
            file_id: "drive-file".into(),
            file_name: "orders.csv".into(),
            display_name: "Orders".into(),
            description: None,
            source_metadata: json!({"provider":"google_drive"}),
            bytes_downloaded: 0,
            max_bytes: 1024,
            error_message: None,
            created_at: Utc::now(),
            started_at: Some(Utc::now()),
            completed_at: None,
        }
    }

    fn service(
        jobs: MockGoogleDriveJobRepository,
        raw: MockRawRepository,
        storage: MockRawStorageManager,
        importer: MockGoogleDriveImporter,
    ) -> GoogleDriveRawImportService {
        GoogleDriveRawImportService::new(
            Arc::new(jobs),
            Arc::new(raw),
            Arc::new(storage),
            Arc::new(importer),
            LimitedWorkloadService::new(Arc::new(Unlimited), WorkloadClass::ExternalRawImport),
        )
    }

    #[tokio::test]
    async fn rejects_cancelled_imports_before_provider_work() {
        let mut jobs = MockGoogleDriveJobRepository::new();
        jobs.expect_fail_google_drive_import_job()
            .returning(|_, _| Box::pin(async { Ok(()) }));
        let error = service(
            jobs,
            MockRawRepository::new(),
            MockRawStorageManager::new(),
            MockGoogleDriveImporter::new(),
        )
        .run(Uuid::new_v4(), &CancelledTask)
        .await
        .unwrap_err();
        assert_eq!(error, "Google Drive import cancelled");
    }

    #[tokio::test]
    async fn records_provider_failures_and_recovers_durable_results() {
        let job_id = Uuid::new_v4();
        let record = job(job_id);
        let mut jobs = MockGoogleDriveJobRepository::new();
        jobs.expect_start_google_drive_import_job()
            .returning(move |_| {
                let record = record.clone();
                Box::pin(async move { Ok(Some(record)) })
            });
        jobs.expect_fail_google_drive_import_job()
            .returning(|_, _| Box::pin(async { Ok(()) }));
        let mut storage = MockRawStorageManager::new();
        storage
            .expect_original_path()
            .returning(|_, _| Ok(PathBuf::from("/tmp/orders.csv")));
        let mut importer = MockGoogleDriveImporter::new();
        importer
            .expect_download()
            .returning(|_, _, _, _| Box::pin(async { Err("drive unavailable".into()) }));
        let error = service(jobs, MockRawRepository::new(), storage, importer)
            .run(job_id, &UncancellableTask)
            .await
            .unwrap_err();
        assert_eq!(error, "drive unavailable");

        let asset_id = Uuid::new_v4();
        let mut recovered_jobs = MockGoogleDriveJobRepository::new();
        recovered_jobs
            .expect_start_google_drive_import_job()
            .returning(|_| Box::pin(async { Ok(None) }));
        recovered_jobs
            .expect_get_imported_file_count()
            .returning(move |_| Box::pin(async move { Ok(Some((asset_id, 2))) }));
        let output = service(
            recovered_jobs,
            MockRawRepository::new(),
            MockRawStorageManager::new(),
            MockGoogleDriveImporter::new(),
        )
        .run(job_id, &UncancellableTask)
        .await
        .unwrap();
        assert_eq!((output.raw_asset_id, output.files_imported), (asset_id, 2));
    }

    #[tokio::test]
    async fn reports_a_missing_durable_job() {
        let job_id = Uuid::new_v4();
        let mut jobs = MockGoogleDriveJobRepository::new();
        jobs.expect_start_google_drive_import_job()
            .returning(|_| Box::pin(async { Ok(None) }));
        jobs.expect_get_imported_file_count()
            .returning(|_| Box::pin(async { Ok(None) }));
        jobs.expect_fail_google_drive_import_job()
            .returning(|_, _| Box::pin(async { Ok(()) }));
        let error = service(
            jobs,
            MockRawRepository::new(),
            MockRawStorageManager::new(),
            MockGoogleDriveImporter::new(),
        )
        .run(job_id, &UncancellableTask)
        .await
        .unwrap_err();
        assert_eq!(error, "Google Drive import job not found");
    }

    #[tokio::test]
    async fn compensates_storage_when_post_download_processing_fails() {
        let job_id = Uuid::new_v4();
        let record = job(job_id);
        let workspace_id = record.workspace_id;
        let mut jobs = MockGoogleDriveJobRepository::new();
        jobs.expect_start_google_drive_import_job()
            .returning(move |_| {
                let record = record.clone();
                Box::pin(async move { Ok(Some(record)) })
            });
        jobs.expect_fail_google_drive_import_job()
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
        let mut importer = MockGoogleDriveImporter::new();
        importer
            .expect_download()
            .returning(|_, _, _, _| Box::pin(async { Ok(()) }));
        let error = service(jobs, raw, storage, importer)
            .run(job_id, &UncancellableTask)
            .await
            .unwrap_err();
        assert_eq!(error, "invalid download");
    }

    #[test]
    fn google_drive_command_redacts_debug_and_rejects_credentials() {
        let job_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();

        let valid = GoogleDriveRawImportCommand::new(
            job_id,
            ws_id,
            "drive-file-123",
            "data.csv",
            "Data",
            None,
            serde_json::json!({"provider": "google_drive"}),
            1024,
        );
        assert!(valid.is_ok());
        let cmd = valid.unwrap();
        let debug_str = format!("{:?}", cmd);
        assert!(debug_str.contains("[REDACTED/SOURCE_METADATA]"));

        // Reject secrets
        let secret_cmd = GoogleDriveRawImportCommand::new(
            job_id,
            ws_id,
            "drive-file-123",
            "data.csv",
            "Data",
            None,
            serde_json::json!({"access_token": "secret123"}),
            1024,
        );
        assert!(secret_cmd.is_err());

        // Reject empty or nil fields
        assert!(GoogleDriveRawImportCommand::new(Uuid::nil(), ws_id, "id", "file", "name", None, serde_json::json!({}), 1024).is_err());
        assert!(GoogleDriveRawImportCommand::new(job_id, Uuid::nil(), "id", "file", "name", None, serde_json::json!({}), 1024).is_err());
        assert!(GoogleDriveRawImportCommand::new(job_id, ws_id, "", "file", "name", None, serde_json::json!({}), 1024).is_err());
        assert!(GoogleDriveRawImportCommand::new(job_id, ws_id, "id", "", "name", None, serde_json::json!({}), 1024).is_err());
        assert!(GoogleDriveRawImportCommand::new(job_id, ws_id, "id", "file", "", None, serde_json::json!({}), 1024).is_err());
    }
}
