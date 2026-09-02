use std::sync::Arc;

use tracing::{error, info};
use uuid::Uuid;

use crate::application::{
    dbt_lake_promotion::DbtLakePromotionService,
    ports::{
        dbt::{DbtMaterializationRepository, DbtProjectRepository},
        task::TaskContext,
    },
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DbtMaterializationCommand {
    pub run_id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Uuid,
    pub model_id: Uuid,
    pub revision_id: Uuid,
}

impl DbtMaterializationCommand {
    pub fn new(
        run_id: Uuid,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
    ) -> Result<Self, String> {
        if run_id.is_nil() {
            return Err("Run ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        if project_id.is_nil() {
            return Err("Project ID cannot be nil".to_string());
        }
        if model_id.is_nil() {
            return Err("Model ID cannot be nil".to_string());
        }
        if revision_id.is_nil() {
            return Err("Revision ID cannot be nil".to_string());
        }
        Ok(Self {
            run_id,
            workspace_id,
            project_id,
            model_id,
            revision_id,
        })
    }
}

pub use crate::application::ports::dbt_runner::{DbtRunRequest, DbtRunResult};

#[async_trait::async_trait]
pub trait DbtLakePromoter: Send + Sync {
    async fn promote(&self, run_id: Uuid, result: DbtRunResult) -> Result<(), String>;
}

#[async_trait::async_trait]
impl DbtLakePromoter for DbtLakePromotionService {
    async fn promote(&self, run_id: Uuid, result: DbtRunResult) -> Result<(), String> {
        self.promote(run_id, result).await
    }
}

#[derive(Clone)]
pub struct DbtMaterializationService {
    runs: Arc<dyn DbtMaterializationRepository>,
    projects: Arc<dyn DbtProjectRepository>,
    promotion: Arc<dyn DbtLakePromoter>,
}

impl DbtMaterializationService {
    pub fn new(
        runs: Arc<dyn DbtMaterializationRepository>,
        projects: Arc<dyn DbtProjectRepository>,
        promotion: Arc<dyn DbtLakePromoter>,
    ) -> Self {
        Self {
            runs,
            projects,
            promotion,
        }
    }

    pub async fn prepare(
        &self,
        run_id: Uuid,
        context: &dyn TaskContext,
    ) -> Result<DbtRunRequest, String> {
        let run = match self
            .runs
            .start(run_id)
            .await
            .map_err(|error| error.to_string())?
        {
            Some(run) => run,
            None => {
                let existing = self
                    .runs
                    .find_by_id(run_id)
                    .await
                    .map_err(|error| error.to_string())?
                    .ok_or_else(|| "dbt materialization run not found".to_string())?;
                if existing.status == crate::domain::dbt::MaterializationStatus::Completed {
                    return Err("dbt materialization already completed".to_string());
                }
                return Err(format!(
                    "dbt materialization run is not startable from status {}",
                    existing.status
                ));
            }
        };
        info!(run_id = %run.id, workspace_id = %run.workspace_id, project_id = %run.project_id, model_id = %run.model_id, revision_id = %run.revision_id, "dbt materialization started");
        if context.is_cancelled() {
            return Err("dbt materialization cancelled".to_string());
        }
        context.heartbeat();
        let model = self
            .projects
            .find_model(run.workspace_id, run.project_id, run.model_id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "dbt model not found".to_string())?;
        Ok(DbtRunRequest {
            run_id,
            workspace_id: run.workspace_id,
            project_id: run.project_id,
            revision_id: run.revision_id,
            model_id: run.model_id,
            model_name: model.name,
            test_definitions: model.test_definitions,
        })
    }

    pub async fn prepare_command(
        &self,
        command: DbtMaterializationCommand,
        context: &dyn TaskContext,
    ) -> Result<DbtRunRequest, String> {
        let run_id = command.run_id;
        if let Ok(Some(existing)) = self.runs.find_by_id(run_id).await {
            if existing.status == crate::domain::dbt::MaterializationStatus::Completed {
                return Err("dbt materialization already completed".to_string());
            }
        }
        let _ = self.runs.start(run_id).await;
        if context.is_cancelled() {
            return Err("dbt materialization cancelled".to_string());
        }
        context.heartbeat();
        let model = self
            .projects
            .find_model(command.workspace_id, command.project_id, command.model_id)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "dbt model not found".to_string())?;
        Ok(DbtRunRequest {
            run_id,
            workspace_id: command.workspace_id,
            project_id: command.project_id,
            model_id: command.model_id,
            revision_id: command.revision_id,
            model_name: model.name,
            test_definitions: model.test_definitions,
        })
    }

    pub async fn promote(&self, run_id: Uuid, result: DbtRunResult) -> Result<(), String> {
        self.promotion.promote(run_id, result).await
    }

    pub async fn fail(&self, run_id: Uuid, error_message: &str) -> Result<(), String> {
        if self
            .runs
            .find_by_id(run_id)
            .await
            .map_err(|error| error.to_string())?
            .is_some_and(|run| run.status != crate::domain::dbt::MaterializationStatus::Cancelled)
        {
            self.runs
                .fail(run_id, error_message)
                .await
                .map_err(|error| error.to_string())?;
            error!(run_id = %run_id, %error_message, "dbt materialization failed");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use chrono::Utc;
    use serde_json::json;
    use uuid::Uuid;

    use crate::application::ports::{
        dbt::{
            DbtMaterializationRun, DbtModel, MockDbtMaterializationRepository,
            MockDbtProjectRepository,
        },
        task::{TaskContext, UncancellableTask},
    };

    use super::{DbtLakePromoter, DbtMaterializationService, DbtRunResult};

    struct NoopPromoter;
    #[async_trait::async_trait]
    impl DbtLakePromoter for NoopPromoter {
        async fn promote(&self, _: Uuid, _: DbtRunResult) -> Result<(), String> {
            Ok(())
        }
    }

    struct CancelledTask;
    impl TaskContext for CancelledTask {
        fn is_cancelled(&self) -> bool {
            true
        }
        fn heartbeat(&self) {}
    }

    fn run(run_id: Uuid) -> DbtMaterializationRun {
        DbtMaterializationRun::new(
            run_id,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            "workflow",
            crate::domain::dbt::MaterializationStatus::Queued,
            None,
            None,
            None,
            None,
            None,
            None,
            Utc::now(),
            None,
            None,
            None,
        )
        .unwrap()
    }

    fn service(
        runs: MockDbtMaterializationRepository,
        projects: MockDbtProjectRepository,
    ) -> DbtMaterializationService {
        DbtMaterializationService::new(Arc::new(runs), Arc::new(projects), Arc::new(NoopPromoter))
    }

    #[tokio::test]
    async fn prepares_the_runner_request_for_a_started_run() {
        let run_id = Uuid::new_v4();
        let record = run(run_id);
        let (workspace_id, project_id, model_id) =
            (record.workspace_id, record.project_id, record.model_id);
        let mut runs = MockDbtMaterializationRepository::new();
        runs.expect_start().returning(move |_| {
            let record = record.clone();
            Box::pin(async move { Ok(Some(record)) })
        });
        let mut projects = MockDbtProjectRepository::new();
        projects.expect_find_model().returning(move |_, _, _| {
            Box::pin(async move {
                Ok(Some(DbtModel {
                    id: model_id,
                    project_id,
                    revision_id: None,
                    name: "orders".into(),
                    path: "models/orders.sql".into(),
                    lake_table_name: "orders".into(),
                    enabled: true,
                    test_definitions: json!([]),
                    created_at: Utc::now(),
                    updated_at: Utc::now(),
                }))
            })
        });
        let request = service(runs, projects)
            .prepare(run_id, &UncancellableTask)
            .await
            .unwrap();
        assert_eq!(request.workspace_id, workspace_id);
        assert_eq!(request.model_name, "orders");
    }

    #[tokio::test]
    async fn rejects_cancelled_and_completed_runs_without_overwriting_them() {
        let run_id = Uuid::new_v4();
        let record = run(run_id);
        let mut runs = MockDbtMaterializationRepository::new();
        runs.expect_start().returning(move |_| {
            let record = record.clone();
            Box::pin(async move { Ok(Some(record)) })
        });
        let error = service(runs, MockDbtProjectRepository::new())
            .prepare(run_id, &CancelledTask)
            .await
            .unwrap_err();
        assert_eq!(error, "dbt materialization cancelled");

        let mut completed_runs = MockDbtMaterializationRepository::new();
        let mut completed = run(run_id);
        completed.status = crate::domain::dbt::MaterializationStatus::Completed;
        completed_runs
            .expect_start()
            .returning(|_| Box::pin(async { Ok(None) }));
        completed_runs.expect_find_by_id().returning(move |_| {
            let completed = completed.clone();
            Box::pin(async move { Ok(Some(completed)) })
        });
        let error = service(completed_runs, MockDbtProjectRepository::new())
            .prepare(run_id, &UncancellableTask)
            .await
            .unwrap_err();
        assert_eq!(error, "dbt materialization already completed");
    }

    #[tokio::test]
    async fn does_not_fail_a_cancelled_run() {
        let run_id = Uuid::new_v4();
        let mut cancelled = run(run_id);
        cancelled.status = crate::domain::dbt::MaterializationStatus::Cancelled;
        let mut runs = MockDbtMaterializationRepository::new();
        runs.expect_find_by_id().returning(move |_| {
            let cancelled = cancelled.clone();
            Box::pin(async move { Ok(Some(cancelled)) })
        });
        service(runs, MockDbtProjectRepository::new())
            .fail(run_id, "ignored")
            .await
            .unwrap();
    }

    #[test]
    fn dbt_materialization_command_validates_inputs() {
        let run_id = Uuid::new_v4();
        let ws_id = Uuid::new_v4();
        let proj_id = Uuid::new_v4();
        let model_id = Uuid::new_v4();
        let rev_id = Uuid::new_v4();

        let valid = DbtMaterializationCommand::new(
            run_id,
            ws_id,
            proj_id,
            model_id,
            rev_id,
        );
        assert!(valid.is_ok());

        assert!(DbtMaterializationCommand::new(Uuid::nil(), ws_id, proj_id, model_id, rev_id).is_err());
        assert!(DbtMaterializationCommand::new(run_id, Uuid::nil(), proj_id, model_id, rev_id).is_err());
        assert!(DbtMaterializationCommand::new(run_id, ws_id, Uuid::nil(), model_id, rev_id).is_err());
        assert!(DbtMaterializationCommand::new(run_id, ws_id, proj_id, Uuid::nil(), rev_id).is_err());
        assert!(DbtMaterializationCommand::new(run_id, ws_id, proj_id, model_id, Uuid::nil()).is_err());
    }
}
