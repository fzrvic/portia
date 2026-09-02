use std::{collections::HashMap, sync::Arc};

use uuid::Uuid;

use crate::application::ports::{
    lake::{LakeCatalogManager, LakeJobRepository, LakeRepository},
    raw::{RawRepository, RawStorageManager},
    task::TaskContext,
};
use crate::application::workload_limiter::LimitedWorkloadService;
use crate::domain::lake::LakeTableName;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LakeIngestionResult {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub created_tables: usize,
}

#[derive(Clone)]
pub struct LakeIngestionService {
    job_repo: Arc<dyn LakeJobRepository>,
    raw_repo: Arc<dyn RawRepository>,
    raw_storage: Arc<dyn RawStorageManager>,
    catalog: Arc<dyn LakeCatalogManager>,
    lake_repo: Arc<dyn LakeRepository>,
    workload: LimitedWorkloadService,
}

impl LakeIngestionService {
    pub fn new(
        job_repo: Arc<dyn LakeJobRepository>,
        raw_repo: Arc<dyn RawRepository>,
        raw_storage: Arc<dyn RawStorageManager>,
        catalog: Arc<dyn LakeCatalogManager>,
        lake_repo: Arc<dyn LakeRepository>,
        workload: LimitedWorkloadService,
    ) -> Self {
        Self {
            job_repo,
            raw_repo,
            raw_storage,
            catalog,
            lake_repo,
            workload,
        }
    }

    pub async fn run(
        &self,
        job_id: Uuid,
        context: &dyn TaskContext,
    ) -> Result<LakeIngestionResult, String> {
        let _permit = self.workload.acquire().await?;
        match self.run_inner(job_id, context).await {
            Ok(result) => Ok(result),
            Err(error) => {
                let _ = self.job_repo.fail_lake_import_job(job_id, &error).await;
                Err(error)
            }
        }
    }

    async fn run_inner(
        &self,
        job_id: Uuid,
        context: &dyn TaskContext,
    ) -> Result<LakeIngestionResult, String> {
        let job = match self.job_repo.start_lake_import_job(job_id).await? {
            Some(job) => job,
            None => self
                .job_repo
                .find_lake_import_job_by_id(job_id)
                .await?
                .ok_or_else(|| "Lake import job not found".to_string())?,
        };
        if job.status == "COMPLETED" {
            let ids: Vec<Uuid> =
                serde_json::from_value(job.created_table_ids).map_err(|error| error.to_string())?;
            return Ok(LakeIngestionResult {
                job_id,
                workspace_id: job.workspace_id,
                created_tables: ids.len(),
            });
        }

        let raw_file_ids: Vec<Uuid> =
            serde_json::from_value(job.raw_file_ids).map_err(|error| error.to_string())?;
        let names: HashMap<Uuid, String> =
            serde_json::from_value(job.table_names).map_err(|error| error.to_string())?;
        let files = self
            .raw_repo
            .get_raw_files_by_ids(job.workspace_id, &raw_file_ids)
            .await?;
        if files.len() != raw_file_ids.len() {
            return Err("A selected raw file was not found".to_string());
        }

        let mut created = Vec::new();
        for file in files {
            if context.is_cancelled() {
                self.compensate(job.workspace_id, &created).await;
                return Err("Lake import cancelled".to_string());
            }
            context.heartbeat();
            if let Err(error) = self.raw_storage.hydrate_asset(file.raw_asset_id).await {
                self.compensate(job.workspace_id, &created).await;
                return Err(error);
            }
            let requested = names.get(&file.id).cloned().unwrap_or_else(|| {
                std::path::Path::new(&file.relative_path)
                    .file_stem()
                    .and_then(|value| value.to_str())
                    .unwrap_or("table")
                    .to_string()
            });
            let requested = LakeTableName::new(&requested)?;
            let imports = match self
                .catalog
                .import_file(job.workspace_id, &file, &requested)
                .await
            {
                Ok(imports) => imports,
                Err(error) => {
                    self.compensate(job.workspace_id, &created).await;
                    return Err(error);
                }
            };
            for imported in imports {
                match self
                    .lake_repo
                    .register_raw_file_table(
                        job.workspace_id,
                        file.id,
                        imported.name.as_str(),
                        imported.source_relation.as_deref(),
                        imported.row_count(),
                        imported.schema_json(),
                    )
                    .await
                {
                    Ok(record) => created.push((record.id, imported.name)),
                    Err(error) => {
                        let _ = self
                            .catalog
                            .drop_table(job.workspace_id, &imported.name)
                            .await;
                        self.compensate(job.workspace_id, &created).await;
                        return Err(error);
                    }
                }
            }
        }
        let ids = created.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        if let Err(error) = self.job_repo.complete_lake_import_job(job_id, &ids).await {
            self.compensate(job.workspace_id, &created).await;
            return Err(error);
        }
        Ok(LakeIngestionResult {
            job_id,
            workspace_id: job.workspace_id,
            created_tables: ids.len(),
        })
    }

    async fn compensate(&self, workspace_id: Uuid, created: &[(Uuid, LakeTableName)]) {
        for (table_id, name) in created.iter().rev() {
            let _ = self
                .lake_repo
                .delete_lake_table(workspace_id, *table_id)
                .await;
            let _ = self.catalog.drop_table(workspace_id, name).await;
        }
    }
}
