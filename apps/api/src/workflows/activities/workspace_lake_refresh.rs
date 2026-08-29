use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};

use temporalio_sdk::activities::{ActivityContext, ActivityError};
use tracing::{error, info};

use super::{activity_error, JobActivities};
use crate::{
    domain::lake_refresh_scope::LakeRefreshScope,
    workflows::workspace_lake_refresh::WorkspaceLakeRefreshInput,
};

pub(super) async fn run(
    activities: Arc<JobActivities>,
    ctx: ActivityContext,
    input: WorkspaceLakeRefreshInput,
) -> Result<(), ActivityError> {
    if activities
        .workspace_lake_refresh_repo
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
            let _ = activities
                .workspace_lake_refresh_repo
                .fail(input.job_id, &error.to_string())
                .await;
            return Err(activity_error(error));
        }
    };
    if let Err(error) = sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(input.workspace_id.to_string())
        .execute(&mut *workspace_lock)
        .await
    {
        let _ = workspace_lock.rollback().await;
        let _ = activities
            .workspace_lake_refresh_repo
            .fail(input.job_id, &error.to_string())
            .await;
        return Err(activity_error(error));
    }
    let backups = Arc::new(Mutex::new(Vec::<(PathBuf, Option<PathBuf>)>::new()));
    let refresh: Result<(), ActivityError> = async {
        if ctx.is_cancelled() {
            return Err(ActivityError::cancelled());
        }
        let datasets = activities
            .dataset_repo
            .list(input.workspace_id)
            .await
            .map_err(activity_error)?;
        let tables = activities
            .lake_repo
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
        let environments = activities
            .environment_repo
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
            let (stable, backup) = activities
                .lake_environment_reconciler
                .reconcile_and_swap_environment(
                    input.workspace_id,
                    environment.id,
                    environment.provider_type.clone(),
                    memberships.clone(),
                    preserve_unaffected_datasets,
                    input.job_id,
                )
                .await
                .map_err(|error| {
                    let _ = activities
                        .workspace_lake_refresh_repo
                        .fail(input.job_id, &error);
                    activity_error(error)
                })?;
            backups
                .lock()
                .expect("refresh backup lock poisoned")
                .push((stable, backup));
        }
        let lake_revision = activities
            .lake_change_outbox_repo
            .max_revision(&input.event_ids)
            .await
            .map_err(activity_error)?;
        activities
            .workspace_lake_refresh_repo
            .record_applied_revision(input.job_id, &environment_ids, lake_revision)
            .await
            .map_err(activity_error)?;
        activities
            .lake_change_outbox_repo
            .acknowledge(&input.event_ids)
            .await
            .map_err(activity_error)?;
        activities
            .workspace_lake_refresh_repo
            .complete(input.job_id)
            .await
            .map_err(activity_error)
    }
    .await;
    let _ = workspace_lock.rollback().await;
    if let Err(error) = &refresh {
        {
            let backups = backups.lock().expect("refresh backup lock poisoned");
            let _ = activities
                .lake_environment_reconciler
                .restore_backups(&backups);
        }
        error!(workspace_id = %input.workspace_id, job_id = %input.job_id, error = ?error, "workspace lake refresh failed");
        let _ = activities
            .workspace_lake_refresh_repo
            .fail(input.job_id, &format!("{error:?}"))
            .await;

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

fn refresh_scope(scope: &LakeRefreshScope) -> &'static str {
    match scope {
        LakeRefreshScope::FullWorkspace => "full",
        LakeRefreshScope::Tables(_) => "targeted",
    }
}

#[cfg(test)]
mod tests {
    use super::refresh_scope;
    use crate::domain::lake_refresh_scope::LakeRefreshScope;

    #[test]
    fn refresh_scope_labels_full_and_targeted_refreshes() {
        assert_eq!(refresh_scope(&LakeRefreshScope::FullWorkspace), "full");
        assert_eq!(
            refresh_scope(&LakeRefreshScope::Tables(Vec::new())),
            "targeted"
        );
    }
}
