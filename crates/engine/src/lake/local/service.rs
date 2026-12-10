//! Coordinates durable lake publication and its disposable metadata projection.
use super::{
    model::{CatalogStatus, Publication},
    publication::LocalCatalogPublisher,
    repository::CatalogRepository,
};
use crate::local_runtime::cancellation::Cancellation;
use std::sync::Arc;
use uuid::Uuid;
pub struct LocalCatalogService {
    repository: Arc<dyn CatalogRepository>,
    publisher: Arc<dyn LocalCatalogPublisher>,
    consumer: Option<Arc<dyn super::publication::PublicationConsumer>>,
}
impl LocalCatalogService {
    pub fn new(
        repository: Arc<dyn CatalogRepository>,
        publisher: Arc<dyn LocalCatalogPublisher>,
    ) -> Self {
        Self {
            repository,
            publisher,
            consumer: None,
        }
    }
    pub fn with_consumer(
        mut self,
        consumer: Arc<dyn super::publication::PublicationConsumer>,
    ) -> Self {
        self.consumer = Some(consumer);
        self
    }
    pub fn status(&self, workspace: Uuid) -> Result<CatalogStatus, String> {
        self.repository.get(workspace)
    }
    pub fn mark_pending(&self, workspace: Uuid) -> Result<(), String> {
        self.repository.pending(workspace, None)
    }
    pub fn reconcile(
        &self,
        workspace: Uuid,
        cancellation: &Cancellation,
    ) -> Result<Publication, String> {
        let result = self
            .publisher
            .publish(workspace, cancellation)
            .and_then(|publication| {
                self.repository.save(&publication)?;
                if let Some(consumer) = &self.consumer {
                    consumer.apply(&publication, cancellation)?;
                }
                Ok(publication)
            });
        if let Err(error) = &result {
            self.repository.pending(workspace, Some(error))?;
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    struct Projection(Mutex<CatalogStatus>, Mutex<bool>);
    impl CatalogRepository for Projection {
        fn get(&self, _: Uuid) -> Result<CatalogStatus, String> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn pending(&self, _: Uuid, error: Option<&str>) -> Result<(), String> {
            let mut v = self.0.lock().unwrap();
            v.pending = true;
            v.error = error.map(str::to_string);
            Ok(())
        }
        fn save(&self, p: &Publication) -> Result<(), String> {
            if *self.1.lock().unwrap() {
                return Err("projection unavailable".into());
            }
            *self.0.lock().unwrap() = CatalogStatus {
                publication: Some(p.clone()),
                pending: false,
                error: None,
            };
            Ok(())
        }
    }
    struct Publisher(Publication);
    impl LocalCatalogPublisher for Publisher {
        fn publish(&self, _: Uuid, _: &Cancellation) -> Result<Publication, String> {
            Ok(self.0.clone())
        }
    }
    #[test]
    fn committed_lake_projection_can_be_repaired_after_metadata_failure() {
        let id = Uuid::new_v4();
        let p = Publication {
            workspace_id: id,
            source_revision: 3,
            snapshot_id: 4,
            tables: vec![],
        };
        let repo = Arc::new(Projection(
            Mutex::new(CatalogStatus {
                publication: None,
                pending: true,
                error: None,
            }),
            Mutex::new(true),
        ));
        let service = LocalCatalogService::new(repo.clone(), Arc::new(Publisher(p.clone())));
        assert!(service.reconcile(id, &Cancellation::default()).is_err());
        assert!(service.status(id).unwrap().pending);
        *repo.1.lock().unwrap() = false;
        assert_eq!(service.reconcile(id, &Cancellation::default()).unwrap(), p);
        assert!(!service.status(id).unwrap().pending);
    }
}
