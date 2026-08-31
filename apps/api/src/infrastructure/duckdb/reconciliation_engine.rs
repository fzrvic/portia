use std::path::PathBuf;
use uuid::Uuid;

use super::{lake::EnvironmentDatabase, reconciliation::build_reconciled_database};
use crate::application::ports::workspace_lake_refresh::LakeEnvironmentReconciler;

#[derive(Debug, Default, Clone)]
pub struct DuckDbLakeEnvironmentReconciler;

#[async_trait::async_trait]
impl LakeEnvironmentReconciler for DuckDbLakeEnvironmentReconciler {
    async fn reconcile_and_swap_environment(
        &self,
        workspace_id: Uuid,
        environment_id: Uuid,
        provider: String,
        memberships: Vec<(String, String)>,
        preserve_unaffected_datasets: bool,
        job_id: Uuid,
    ) -> Result<(PathBuf, Option<PathBuf>), String> {
        let provider_clone = provider.clone();
        let staged = tokio::task::spawn_blocking(move || {
            build_reconciled_database(
                workspace_id,
                environment_id,
                &provider_clone,
                &memberships,
                preserve_unaffected_datasets,
            )
        })
        .await
        .map_err(|error| error.to_string())??;

        let stable = EnvironmentDatabase::from_provider_str(environment_id, &provider)?.db_path();
        let backup = stable.with_extension(format!("refresh.{job_id}"));
        if stable.exists() {
            std::fs::rename(&stable, &backup).map_err(|e| e.to_string())?;
        }
        if let Err(error) = std::fs::rename(&staged, &stable) {
            if backup.exists() {
                let _ = std::fs::rename(&backup, &stable);
            }
            return Err(error.to_string());
        }

        Ok((stable, if backup.exists() { Some(backup) } else { None }))
    }

    fn restore_backups(&self, backups: &[(PathBuf, Option<PathBuf>)]) -> Result<(), String> {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn restore_environment_backups_restores_the_previous_database() {
        let reconciler = DuckDbLakeEnvironmentReconciler;
        let directory =
            std::env::temp_dir().join(format!("learnsql-refresh-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).expect("create temporary directory");
        let stable = directory.join("environment.duckdb");
        let backup = directory.join("environment.refresh.backup");
        fs::write(&stable, "new").expect("write replacement database");
        fs::write(&backup, "previous").expect("write backup database");

        reconciler
            .restore_backups(&[(stable.clone(), Some(backup.clone()))])
            .expect("restore backup");

        assert_eq!(
            fs::read_to_string(&stable).expect("read restored database"),
            "previous"
        );
        assert!(!backup.exists());
        fs::remove_dir_all(directory).expect("remove temporary directory");
    }
}
