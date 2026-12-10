//! Propagation is feature-owned and idempotent per query environment.
use super::{
    model::{LocalDataset, LocalEnvironment},
    repository::LocalDatasetRepository,
};
use crate::{
    lake::local::{model::Publication, publication::PublicationConsumer},
    local_runtime::cancellation::Cancellation,
};
use std::sync::Arc;
pub trait LocalEnvironmentMaterializer: Send + Sync {
    fn apply(
        &self,
        publication: &Publication,
        environment: &LocalEnvironment,
        datasets: &[LocalDataset],
        cancellation: &Cancellation,
    ) -> Result<(), String>;
}
pub struct DatasetPropagation {
    repository: Arc<dyn LocalDatasetRepository>,
    materializer: Arc<dyn LocalEnvironmentMaterializer>,
}
impl DatasetPropagation {
    pub fn new(
        repository: Arc<dyn LocalDatasetRepository>,
        materializer: Arc<dyn LocalEnvironmentMaterializer>,
    ) -> Self {
        Self {
            repository,
            materializer,
        }
    }
}
impl PublicationConsumer for DatasetPropagation {
    fn apply(&self, publication: &Publication, cancellation: &Cancellation) -> Result<(), String> {
        let datasets = self.repository.datasets(publication.workspace_id)?;
        let mut errors = vec![];
        for environment in self.repository.environments(publication.workspace_id)? {
            let selected = environment
                .dataset_ids
                .iter()
                .map(|id| {
                    datasets
                        .iter()
                        .find(|d| d.id == *id)
                        .cloned()
                        .ok_or_else(|| "An environment's dataset is missing".to_string())
                })
                .collect::<Result<Vec<_>, _>>();
            let applied = selected
                .and_then(|datasets| {
                    self.materializer
                        .apply(publication, &environment, &datasets, cancellation)
                })
                .and_then(|_| {
                    self.repository.environment_applied(
                        publication.workspace_id,
                        environment.id,
                        environment.revision,
                        publication.source_revision,
                        publication.snapshot_id,
                    )
                });
            if let Err(error) = applied {
                self.repository.environment_failed(
                    publication.workspace_id,
                    environment.id,
                    &error,
                )?;
                errors.push(format!("{}: {error}", environment.name));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "Environment propagation pending: {}",
                errors.join("; ")
            ))
        }
    }
}
