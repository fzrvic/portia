use std::{sync::Arc, time::Duration};
use uuid::Uuid;

use super::{
    client::{DownloadError, UrlDownload, UrlDownloadProgress, UrlDownloader},
    model::{parse_source_url, UrlImportIdentity, UrlImportStatus},
};
use crate::{
    raw_assets::{
        repository::{UrlAssetFiles, UrlImportAttempt, UrlImportExecutionRepository},
        RawStorageManager,
    },
    temporal::{
        task_identity::DurableTaskKind,
        workflow_execution::{WorkflowExecutionStatus, WorkflowStatusDescriber},
        TaskContext,
    },
    workload::LimitedWorkloadService,
};

#[derive(Clone)]
pub struct UrlImportRunner {
    jobs: Arc<dyn UrlImportExecutionRepository>,
    storage: Arc<dyn RawStorageManager>,
    workload: LimitedWorkloadService,
    downloader: Arc<dyn UrlDownload>,
}

impl UrlImportRunner {
    pub fn new(
        jobs: Arc<dyn UrlImportExecutionRepository>,
        storage: Arc<dyn RawStorageManager>,
        workload: LimitedWorkloadService,
    ) -> Self {
        Self {
            jobs,
            storage,
            workload,
            downloader: Arc::new(UrlDownloader::default()),
        }
    }

    pub fn with_downloader(mut self, downloader: Arc<dyn UrlDownload>) -> Self {
        self.downloader = downloader;
        self
    }

    pub async fn run(
        &self,
        identity: UrlImportIdentity,
        attempt_number: u32,
        context: &dyn TaskContext,
    ) -> Result<(), String> {
        context.heartbeat();
        let operation = async {
            let _permit = self.workload.acquire().await?;
            self.execute(identity, attempt_number, context).await
        };
        tokio::pin!(operation);
        let mut heartbeat = tokio::time::interval(Duration::from_secs(5));
        let result = loop {
            tokio::select! {
                value = &mut operation => break value,
                _ = heartbeat.tick() => context.heartbeat(),
                _ = context.cancellation().cancelled() => {
                    break Err("URL import activity was cancelled".into());
                }
            }
        };
        result
    }

    async fn execute(
        &self,
        identity: UrlImportIdentity,
        attempt_number: u32,
        context: &dyn TaskContext,
    ) -> Result<(), String> {
        let Some(attempt) = self.jobs.claim(identity, attempt_number).await? else {
            let current = self.jobs.find_url_job(identity).await?;
            return match current.map(|job| job.status) {
                Some(UrlImportStatus::Queued | UrlImportStatus::Running) => {
                    Err("URL import attempt is no longer active".into())
                }
                _ => Ok(()),
            };
        };

        let result = self.import(identity, &attempt, context).await;
        let _ = self.storage.remove_asset_dir(attempt.candidate_id).await;
        match result {
            Ok(()) => Ok(()),
            Err(ImportFailure::Permanent(code, message)) => {
                self.jobs
                    .terminate(identity, code, message, false, Some(attempt.candidate_id))
                    .await
            }
            Err(ImportFailure::Retryable) => Err("URL import attempt failed".into()),
        }
    }

    async fn import(
        &self,
        identity: UrlImportIdentity,
        attempt: &UrlImportAttempt,
        context: &dyn TaskContext,
    ) -> Result<(), ImportFailure> {
        let candidate = attempt.candidate_id;
        let url = parse_source_url(&attempt.execution_url)
            .map_err(|_| ImportFailure::Permanent("INVALID_URL", "Invalid URL"))?;
        let target = self.storage.asset_dir(candidate).join("download");
        tokio::fs::create_dir_all(target.parent().ok_or(ImportFailure::Retryable)?)
            .await
            .map_err(|_| ImportFailure::Retryable)?;
        let progress = JobDownloadProgress {
            jobs: self.jobs.as_ref(),
            identity,
            candidate,
            context,
        };
        let downloaded = self
            .downloader
            .download(&url, &target, attempt.max_bytes as u64, &progress)
            .await
            .map_err(ImportFailure::from)?;
        let name =
            attempt
                .file_name
                .clone()
                .or(downloaded.file_name)
                .ok_or(ImportFailure::Permanent(
                    "FILENAME_REQUIRED",
                    "Supply a filename with a supported extension",
                ))?;
        let original = self
            .storage
            .original_path(candidate, &name)
            .map_err(|_| ImportFailure::Retryable)?;
        tokio::fs::create_dir_all(original.parent().ok_or(ImportFailure::Retryable)?)
            .await
            .map_err(|_| ImportFailure::Retryable)?;
        tokio::fs::rename(target, &original)
            .await
            .map_err(|_| ImportFailure::Retryable)?;

        let path = original.clone();
        let max_expanded_bytes = attempt.max_bytes as u64;
        tokio::task::spawn_blocking(move || {
            super::files::prepare(candidate, &path, max_expanded_bytes)
        })
        .await
        .map_err(|_| ImportFailure::Retryable)?
        .map_err(|_| {
            ImportFailure::Permanent(
                "UNSUPPORTED_FORMAT",
                "File content or archive is unsupported",
            )
        })?;
        let files = self
            .storage
            .discover_files(candidate)
            .await
            .map_err(|_| ImportFailure::Retryable)?;
        if files.is_empty() {
            return Err(ImportFailure::Permanent(
                "UNSUPPORTED_FORMAT",
                "No supported data files found",
            ));
        }
        progress
            .report(downloaded.bytes_downloaded, None)
            .await
            .map_err(ImportFailure::from)?;
        self.storage
            .upload_asset(candidate)
            .await
            .map_err(|_| ImportFailure::Retryable)?;
        if context.is_cancelled() {
            return Err(ImportFailure::Retryable);
        }
        self.jobs
            .publish(
                identity,
                candidate,
                UrlAssetFiles {
                    file_name: name,
                    original_path: original.to_string_lossy().into_owned(),
                    files,
                },
            )
            .await
            .map_err(|_| ImportFailure::Retryable)?;
        Ok(())
    }

    pub async fn finalize_failed(&self, identity: UrlImportIdentity) -> Result<(), String> {
        self.jobs
            .terminate(
                identity,
                "IMPORT_FAILED",
                "URL import could not complete after retries",
                false,
                None,
            )
            .await
    }

    pub async fn maintain(
        &self,
        workflow_status: &dyn WorkflowStatusDescriber,
    ) -> Result<(), String> {
        self.jobs.reconcile_dispatch_failures().await?;
        for identity in self.jobs.due_workflows().await? {
            let workflow_id = DurableTaskKind::UrlRawImport.format_workflow_id(identity.job_id);
            let Ok(execution) = workflow_status.describe_workflow(&workflow_id).await else {
                continue;
            };
            match execution.status {
                WorkflowExecutionStatus::Running | WorkflowExecutionStatus::NotFound => {}
                WorkflowExecutionStatus::Cancelled => {
                    self.jobs
                        .terminate(
                            identity,
                            "CANCELLED",
                            "URL import was cancelled",
                            true,
                            None,
                        )
                        .await?;
                }
                _ => self.finalize_failed(identity).await?,
            }
        }
        for candidate in self.jobs.expired_candidates().await? {
            if self.storage.delete_asset(candidate).await.is_ok()
                && self.storage.remove_asset_dir(candidate).await.is_ok()
            {
                self.jobs.forget_candidate(candidate).await?;
            }
        }
        Ok(())
    }
}

enum ImportFailure {
    Permanent(&'static str, &'static str),
    Retryable,
}

impl From<DownloadError> for ImportFailure {
    fn from(error: DownloadError) -> Self {
        match error {
            DownloadError::Destination => {
                Self::Permanent("DESTINATION_BLOCKED", "URL destination is not permitted")
            }
            DownloadError::Redirect => Self::Permanent(
                "REDIRECT_LIMIT",
                "URL redirected too many times or to an invalid location",
            ),
            DownloadError::TooLarge => {
                Self::Permanent("DOWNLOAD_TOO_LARGE", "File exceeds the download limit")
            }
            DownloadError::UnsupportedContent => Self::Permanent(
                "UNSUPPORTED_FORMAT",
                "URL did not return supported file content",
            ),
            DownloadError::HttpStatus(status)
                if (400..500).contains(&status) && status != 429 && status != 408 =>
            {
                Self::Permanent(
                    "SOURCE_UNAVAILABLE",
                    "Source did not return a downloadable file",
                )
            }
            _ => Self::Retryable,
        }
    }
}

struct JobDownloadProgress<'a> {
    jobs: &'a dyn UrlImportExecutionRepository,
    identity: UrlImportIdentity,
    candidate: Uuid,
    context: &'a dyn TaskContext,
}

#[async_trait::async_trait]
impl UrlDownloadProgress for JobDownloadProgress<'_> {
    async fn report(&self, downloaded: u64, total: Option<u64>) -> Result<(), DownloadError> {
        if self.context.is_cancelled() {
            return Err(DownloadError::Cancelled);
        }
        self.context.heartbeat();
        let recorded = self
            .jobs
            .progress(
                self.identity,
                self.candidate,
                downloaded as i64,
                total.map(|total| total as i64),
            )
            .await
            .map_err(|_| DownloadError::Storage)?;
        if recorded {
            Ok(())
        } else {
            Err(DownloadError::Cancelled)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::Url;
    use sqlx::PgPool;
    use std::{
        io::{Cursor, Write},
        path::Path,
    };

    use super::super::{
        client::DownloadedUrl,
        model::{NewUrlImport, UrlImportRequest, DEFAULT_MAX_BYTES},
    };
    use crate::{
        raw_assets::{
            repository::{
                PostgresRawRepository, PostgresUrlJobRepository, RawRepository, UrlJobRepository,
            },
            LocalAndObjectRawStorage,
        },
        temporal::task_port::UncancellableTask,
        workload::{TokioWorkloadLimiter, WorkloadClass},
    };

    struct FixtureDownloader;

    #[async_trait::async_trait]
    impl UrlDownload for FixtureDownloader {
        async fn download(
            &self,
            url: &Url,
            target: &Path,
            _max_bytes: u64,
            progress: &dyn UrlDownloadProgress,
        ) -> Result<DownloadedUrl, DownloadError> {
            let bytes = if url.path().ends_with(".zip") {
                let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
                archive
                    .start_file("nested/data.csv", zip::write::SimpleFileOptions::default())
                    .unwrap();
                archive.write_all(b"id,label\n1,fixture\n").unwrap();
                archive.finish().unwrap().into_inner()
            } else {
                b"id,label\n1,fixture\n".to_vec()
            };
            let count = bytes.len() as u64;
            tokio::fs::write(target, bytes).await.unwrap();
            progress.report(count, Some(count)).await?;
            Ok(DownloadedUrl {
                file_name: Some(url.path().trim_start_matches('/').into()),
                bytes_downloaded: count,
            })
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "requires isolated PostgreSQL test databases and local S3-compatible object storage"]
    async fn files_are_uploaded_before_publish_and_retry_returns_same_asset(pool: PgPool) {
        crate::storage::object_storage::ensure_bucket()
            .await
            .unwrap();
        let workspace_id = sqlx::query_scalar(
            "WITH owner AS (INSERT INTO users (email, name) VALUES ('runner@example.com', 'Fixture')
               RETURNING id)
             INSERT INTO workspaces (user_id, name, slug) SELECT id, 'Fixture', 'fixture' FROM owner RETURNING id",
        ).fetch_one(&pool).await.unwrap();
        let jobs = Arc::new(PostgresUrlJobRepository::new(pool.clone()));
        let storage = Arc::new(LocalAndObjectRawStorage::new());
        let mut runner = UrlImportRunner::new(
            jobs.clone(),
            storage.clone(),
            LimitedWorkloadService::new(
                Arc::new(TokioWorkloadLimiter::with_current_limits()),
                WorkloadClass::ExternalRawImport,
            ),
        );
        runner.downloader = Arc::new(FixtureDownloader);

        for name in ["example.csv", "example.zip"] {
            let job = NewUrlImport::new(
                workspace_id,
                UrlImportRequest {
                    url: format!("https://example.com/{name}"),
                    name: None,
                    description: None,
                    file_name: None,
                },
                DEFAULT_MAX_BYTES,
            )
            .unwrap();
            let identity = job.identity;
            jobs.create_with_dispatch(job).await.unwrap();
            runner.run(identity, 1, &UncancellableTask).await.unwrap();
            let job = jobs.find_url_job(identity).await.unwrap().unwrap();
            assert_eq!(job.status, UrlImportStatus::Completed);
            assert_eq!(job.total_bytes, Some(job.bytes_downloaded));
            let asset_id = job.raw_asset_id.unwrap();
            let asset = PostgresRawRepository::new(pool.clone())
                .find_raw_asset(workspace_id, asset_id)
                .await
                .unwrap()
                .unwrap();
            let wire = serde_json::to_value(asset).unwrap();
            assert_eq!(wire["source_type"], "URL");
            assert_eq!(wire["metadata"]["source_host"], "example.com");

            assert!(!storage.asset_dir(asset_id).exists());
            storage.hydrate_asset(asset_id).await.unwrap();
            let files = storage.discover_files(asset_id).await.unwrap();
            assert_eq!(files.len(), 1);
            assert_eq!(files[0].1, "CSV");
            runner.run(identity, 2, &UncancellableTask).await.unwrap();
            assert_eq!(
                jobs.find_url_job(identity)
                    .await
                    .unwrap()
                    .unwrap()
                    .raw_asset_id,
                Some(asset_id)
            );
            storage.delete_asset(asset_id).await.unwrap();
            storage.remove_asset_dir(asset_id).await.unwrap();
        }
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM raw_assets WHERE workspace_id = $1")
                .bind(workspace_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 2);

        // Simulate a database publication failure after the candidate objects are uploaded.
        sqlx::query(
            "ALTER TABLE url_import_jobs ADD CONSTRAINT fixture_reject_completion
             CHECK (status <> 'COMPLETED') NOT VALID",
        )
        .execute(&pool)
        .await
        .unwrap();
        let request = NewUrlImport::new(
            workspace_id,
            UrlImportRequest {
                url: "https://example.com/cancelled.csv".into(),
                name: None,
                description: None,
                file_name: None,
            },
            DEFAULT_MAX_BYTES,
        )
        .unwrap();
        let identity = request.identity;
        jobs.create_with_dispatch(request).await.unwrap();
        assert!(runner.run(identity, 1, &UncancellableTask).await.is_err());
        let running = jobs.find_url_job(identity).await.unwrap().unwrap();
        assert_eq!(running.status, UrlImportStatus::Running);
        assert!(running.raw_asset_id.is_none());
        let candidate: Uuid = sqlx::query_scalar(
            "UPDATE url_import_candidates SET reclaim_after = now() WHERE job_id = $1 RETURNING id",
        )
        .bind(identity.job_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(PostgresRawRepository::new(pool.clone())
            .find_raw_asset(workspace_id, candidate)
            .await
            .unwrap()
            .is_none());
        storage.hydrate_asset(candidate).await.unwrap();
        assert_eq!(storage.discover_files(candidate).await.unwrap().len(), 1);
        jobs.terminate(identity, "CANCELLED", "Fixture cancellation", true, None)
            .await
            .unwrap();
        let cancelled = jobs.find_url_job(identity).await.unwrap().unwrap();
        assert_eq!(cancelled.status, UrlImportStatus::Cancelled);

        let describer = crate::temporal::workflow_execution::MockWorkflowStatusDescriber::new();
        runner.maintain(&describer).await.unwrap();
        assert!(!storage.asset_dir(candidate).exists());
        assert!(storage.hydrate_asset(candidate).await.is_err());
        assert!(jobs.expired_candidates().await.unwrap().is_empty());
    }
}
