use super::super::model::{CatalogStatus, Publication};
use uuid::Uuid;
pub trait CatalogRepository: Send + Sync {
    fn get(&self, workspace: Uuid) -> Result<CatalogStatus, String>;
    fn pending(&self, workspace: Uuid, error: Option<&str>) -> Result<(), String>;
    fn save(&self, publication: &Publication) -> Result<(), String>;
}
