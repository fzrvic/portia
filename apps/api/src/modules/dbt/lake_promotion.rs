use std::sync::Arc;

use uuid::Uuid;

use super::{
    model::MaterializationStatus,
    repository::{DbtMaterializationRepository, DbtProjectRepository},
};
use crate::modules::dbt::runner::DbtRunResult;
use crate::modules::{
    lake::repository::change_outbox::LakeChangeOutboxRepository,
    lake::{
        LakeCatalogManager, LakeChangeEvent, LakeChangeType, LakeProducerType, LakeRepository,
        LakeTableName,
    },
};
use crate::shared::{observability::TelemetryRecorder, storage::ObjectStore};

#[derive(Clone)]
pub struct DbtLakePromotionService {
    runs: Arc<dyn DbtMaterializationRepository>,
    projects: Arc<dyn DbtProjectRepository>,
    lake_repo: Arc<dyn LakeRepository>,
    catalog: Arc<dyn LakeCatalogManager>,
    object_store: Arc<dyn ObjectStore>,
    telemetry: Arc<dyn TelemetryRecorder>,
    lake_change_outbox: Option<Arc<dyn LakeChangeOutboxRepository>>,
}

impl DbtLakePromotionService {
    pub fn new(
        runs: Arc<dyn DbtMaterializationRepository>,
        projects: Arc<dyn DbtProjectRepository>,
        lake_repo: Arc<dyn LakeRepository>,
        catalog: Arc<dyn LakeCatalogManager>,
        object_store: Arc<dyn ObjectStore>,
        telemetry: Arc<dyn TelemetryRecorder>,
        lake_change_outbox: Option<Arc<dyn LakeChangeOutboxRepository>>,
    ) -> Self {
        Self {
            runs,
            projects,
            lake_repo,
            catalog,
            object_store,
            telemetry,
            lake_change_outbox,
        }
    }

    pub async fn promote(&self, run_id: Uuid, result: DbtRunResult) -> Result<(), String> {
        match self.promote_inner(run_id, result).await {
            Ok(()) => {
                self.telemetry.record_promotion("completed");
                Ok(())
            }
            Err(error) => {
                let _ = self.runs.fail(run_id, &error).await;
                self.telemetry.record_promotion("failed");
                Err(error)
            }
        }
    }

    async fn promote_inner(&self, run_id: Uuid, result: DbtRunResult) -> Result<(), String> {
        let run = self
            .runs
            .find_by_id(run_id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "dbt materialization run not found".to_string())?;
        if run.status == MaterializationStatus::Cancelled {
            return Err("dbt materialization cancelled".to_string());
        }
        let model = self
            .projects
            .find_model(run.workspace_id, run.project_id, run.model_id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "dbt model not found".to_string())?;
        let artifact = self
            .object_store
            .get_object(&result.target_database_path)
            .await?;
        let path = std::env::temp_dir().join(format!("learnsql-dbt-run-{run_id}.duckdb"));
        tokio::fs::write(&path, artifact)
            .await
            .map_err(|error| error.to_string())?;
        let lake_name = LakeTableName::new(&model.lake_table_name)?;
        let promotion_result = self
            .catalog
            .import_dbt_relation(
                run.workspace_id,
                &path,
                &result.relation_name,
                &lake_name,
                run_id,
            )
            .await;
        let _ = tokio::fs::remove_file(&path).await;
        let receipt = promotion_result?;

        let table = match self
            .lake_repo
            .register_dbt_materialization(
                run.workspace_id,
                run.model_id,
                run.revision_id,
                run_id,
                lake_name.as_str(),
                &result.relation_name,
                receipt.imported_table.row_count(),
                receipt.imported_table.schema_json(),
            )
            .await
        {
            Ok(table) => table,
            Err(error) => {
                let rollback = self
                    .catalog
                    .rollback_dbt_promotion(run.workspace_id, &lake_name, receipt.rollback_token())
                    .await
                    .err();
                return Err(rollback.map_or_else(
                    || error.clone(),
                    |rollback| format!("{error}; restoring prior Lake table failed: {rollback}"),
                ));
            }
        };

        if let Some(outbox) = &self.lake_change_outbox {
            let _ = outbox
                .record_event(&LakeChangeEvent::new(
                    run.workspace_id,
                    Some(table.id),
                    LakeChangeType::Materialized,
                    LakeProducerType::DbtModel,
                    Some(run.model_id),
                    Some(run.revision_id),
                    Some(run_id),
                ))
                .await;
        }

        if let Err(error) = self
            .runs
            .complete(
                run_id,
                &result.relation_name,
                &result.target_database_path,
                &result.manifest_key,
                &result.run_results_key,
                &result.logs_key,
            )
            .await
        {
            return Err(error.to_string());
        }
        // Backup cleanup is best-effort after the durable run and Lake metadata commit.
        let _ = self
            .catalog
            .finalize_dbt_promotion(run.workspace_id, receipt.rollback_token())
            .await;
        Ok(())
    }
}
