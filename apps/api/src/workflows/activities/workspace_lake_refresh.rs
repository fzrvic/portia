use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use tracing::{error, info};

use super::{activity_error, JobActivities};
use crate::{
    application::ports::{
        dataset::DatasetRepository, environment::EnvironmentRepository, lake::LakeRepository,
        lake_change_outbox::LakeChangeOutboxRepository,
        workspace_lake_refresh::WorkspaceLakeRefreshRepository,
    },
    domain::lake_refresh_scope::LakeRefreshScope,
    infrastructure::postgres::{
        PostgresDatasetRepository, PostgresEnvironmentRepository,
        PostgresLakeChangeOutboxRepository, PostgresLakeRepository,
        PostgresWorkspaceLakeRefreshRepository,
    },
    workflows::workspace_lake_refresh::WorkspaceLakeRefreshInput,
};

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    input: WorkspaceLakeRefreshInput,
) -> Result<(), ActivityError> {
    let jobs = PostgresWorkspaceLakeRefreshRepository::new(activities.pool.clone());
    if jobs
        .start(input.job_id)
        .await
        .map_err(activity_error)?
        .is_none()
    {
        return Ok(());
    }
    let started = Instant::now();
    info!(workspace_id = %input.workspace_id, job_id = %input.job_id, event_count = input.event_ids.len(), "workspace lake refresh started");
    let mut workspace_lock = match activities.pool.begin().await {
        Ok(lock) => lock,
        Err(error) => {
            let _ = jobs.fail(input.job_id, &error.to_string()).await;
            return Err(activity_error(error));
        }
    };
    if let Err(error) = sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(input.workspace_id.to_string())
        .execute(&mut *workspace_lock)
        .await
    {
        let _ = workspace_lock.rollback().await;
        let _ = jobs.fail(input.job_id, &error.to_string()).await;
        return Err(activity_error(error));
    }
    let backups = Arc::new(Mutex::new(Vec::<(PathBuf, Option<PathBuf>)>::new()));
    let refresh: Result<(), ActivityError> = async {
        if ctx.is_cancelled() {
            return Err(ActivityError::cancelled());
        }
        let datasets = PostgresDatasetRepository::new(activities.pool.clone())
            .list(input.workspace_id)
            .await
            .map_err(activity_error)?;
        let tables = PostgresLakeRepository::new(activities.pool.clone())
            .list_lake_tables(input.workspace_id)
            .await
            .map_err(activity_error)?;
        let names: std::collections::HashMap<_, _> = tables
            .into_iter()
            .map(|table| (table.id, table.name))
            .collect();
        let targeted_tables = match &input.scope {
            LakeRefreshScope::FullWorkspace => None,
            LakeRefreshScope::Tables(table_ids) => Some(table_ids.iter().copied().collect::<std::collections::HashSet<_>>()),
        };
        let mut memberships = Vec::new();
        for dataset in datasets {
            let refresh_dataset = targeted_tables.as_ref().is_none_or(|tables| {
                dataset.table_ids.iter().any(|table_id| tables.contains(table_id))
            });
            if !refresh_dataset {
                continue;
            }
            for table_id in dataset.table_ids {
                if let Some(table_name) = names.get(&table_id) {
                    memberships.push((dataset.name.clone(), table_name.clone()));
                }
            }
        }
        let environments = PostgresEnvironmentRepository::new(activities.pool.clone())
            .list(input.workspace_id)
            .await
            .map_err(activity_error)?;
        let environment_ids = environments.iter().map(|environment| environment.id).collect::<Vec<_>>();
        let preserve_unaffected_datasets = targeted_tables.is_some();
        info!(workspace_id = %input.workspace_id, scope = ?input.scope, dataset_relation_count = memberships.len(), "workspace lake refresh selected dataset relations");
        for environment in environments {
            if ctx.is_cancelled() {
                return Err(ActivityError::cancelled());
            }
            if preserve_unaffected_datasets && memberships.is_empty() {
                continue;
            }
            let provider = environment.provider_type.clone();
            let id = environment.id;
            let pairs = memberships.clone();
            let workspace = input.workspace_id;
            let staged = tokio::task::spawn_blocking(move || {
                crate::infrastructure::duckdb::reconciliation::build_reconciled_database(
                    workspace, id, &provider, &pairs, preserve_unaffected_datasets,
                )
            })
            .await
            .map_err(|error| activity_error(error.to_string()))?
            .map_err(activity_error)?;
            let stable = crate::infrastructure::duckdb::lake::environment_db_path(
                environment.id,
                &environment.provider_type,
            )
            .map_err(activity_error)?;
            let backup = stable.with_extension(format!("refresh.{}", input.job_id));
            if stable.exists() {
                std::fs::rename(&stable, &backup).map_err(activity_error)?;
            }
            if let Err(error) = std::fs::rename(&staged, &stable) {
                if backup.exists() {
                    let _ = std::fs::rename(&backup, &stable);
                }
                let _ = jobs.fail(input.job_id, &error.to_string()).await;
                return Err(activity_error(error));
            }
            backups
                .lock()
                .expect("refresh backup lock poisoned")
                .push((stable, if backup.exists() { Some(backup) } else { None }));
        }
        let outbox = PostgresLakeChangeOutboxRepository::new(activities.pool.clone());
        let lake_revision = outbox.max_revision(&input.event_ids).await.map_err(activity_error)?;
        jobs.record_applied_revision(input.job_id, &environment_ids, lake_revision)
            .await
            .map_err(activity_error)?;
        outbox.acknowledge(&input.event_ids).await.map_err(activity_error)?;
        jobs.complete(input.job_id).await.map_err(activity_error)
    }
    .await;
    let _ = workspace_lock.rollback().await;
    if let Err(error) = &refresh {
        {
            let backups = backups.lock().expect("refresh backup lock poisoned");
            let _ = restore_environment_backups(&backups);
        }
        error!(workspace_id = %input.workspace_id, job_id = %input.job_id, error = ?error, "workspace lake refresh failed");
        error!(workspace_id = %input.workspace_id, job_id = %input.job_id, error = ?error, "workspace lake refresh failed");
        let _ = jobs.fail(input.job_id, &format!("{error:?}")).await;
        crate::infrastructure::observability::METRICS
            .refresh(refresh_scope(&input.scope), "failed");
        crate::infrastructure::observability::METRICS.refresh_duration(
            refresh_scope(&input.scope),
            "failed",
            started.elapsed().as_secs_f64(),
        );
    } else {
        for (_, backup) in backups.lock().expect("refresh backup lock poisoned").iter() {
            if let Some(backup) = backup {
                let _ = std::fs::remove_file(backup);
            }
        }
        info!(workspace_id = %input.workspace_id, job_id = %input.job_id, "workspace lake refresh completed");
        crate::infrastructure::observability::METRICS
            .refresh(refresh_scope(&input.scope), "completed");
        crate::infrastructure::observability::METRICS.refresh_duration(
            refresh_scope(&input.scope),
            "completed",
            started.elapsed().as_secs_f64(),
        );
    }
    refresh
}

fn restore_environment_backups(backups: &[(PathBuf, Option<PathBuf>)]) -> Result<(), String> {
    let mut first_error = None;
    for (stable, backup) in backups.iter().rev() {
        if stable.exists() {
            if let Err(error) = std::fs::remove_file(stable) {
                first_error.get_or_insert_with(|| error.to_string());
                continue;
            }
        }
        if let Some(backup) = backup {
            if backup.exists() {
                if let Err(error) = std::fs::rename(backup, stable) {
                    first_error.get_or_insert_with(|| error.to_string());
                }
            }
        }
    }
    first_error.map_or(Ok(()), Err)
}

fn refresh_scope(scope: &LakeRefreshScope) -> &'static str {
    match scope {
        LakeRefreshScope::FullWorkspace => "full",
        LakeRefreshScope::Tables(_) => "targeted",
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{refresh_scope, restore_environment_backups};
    use crate::domain::lake_refresh_scope::LakeRefreshScope;

    #[test]
    fn refresh_scope_labels_full_and_targeted_refreshes() {
        assert_eq!(refresh_scope(&LakeRefreshScope::FullWorkspace), "full");
        assert_eq!(
            refresh_scope(&LakeRefreshScope::Tables(Vec::new())),
            "targeted"
        );
    }

    #[test]
    fn restore_environment_backups_restores_the_previous_database() {
        let directory =
            std::env::temp_dir().join(format!("learnsql-refresh-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).expect("create temporary directory");
        let stable = directory.join("environment.duckdb");
        let backup = directory.join("environment.refresh.backup");
        fs::write(&stable, "new").expect("write replacement database");
        fs::write(&backup, "previous").expect("write backup database");

        restore_environment_backups(&[(stable.clone(), Some(backup.clone()))])
            .expect("restore backup");

        assert_eq!(
            fs::read_to_string(&stable).expect("read restored database"),
            "previous"
        );
        assert!(!backup.exists());
        fs::remove_dir_all(directory).expect("remove temporary directory");
    }
}
