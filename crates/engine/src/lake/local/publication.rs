//! Capability contract; the DuckLake adapter owns SQL, file paths and atomic receipts.
use super::model::Publication;
use crate::local_runtime::cancellation::Cancellation;
use uuid::Uuid;
pub trait LocalCatalogPublisher: Send + Sync {
    fn publish(&self, workspace: Uuid, cancellation: &Cancellation) -> Result<Publication, String>;
}

pub trait PublicationConsumer: Send + Sync {
    fn apply(&self, publication: &Publication, cancellation: &Cancellation) -> Result<(), String>;
}
