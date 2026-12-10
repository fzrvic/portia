use super::super::model::{DatasetMutation, LocalDataset, LocalEnvironment};
use serde_json::Value;
use uuid::Uuid;
pub trait LocalDatasetRepository: Send + Sync {
    fn datasets(&self, workspace: Uuid) -> Result<Vec<LocalDataset>, String>;
    fn environments(&self, workspace: Uuid) -> Result<Vec<LocalEnvironment>, String>;
    fn receipt(&self, workspace: Uuid, task: Uuid) -> Result<Option<Value>, String>;
    fn commit(
        &self,
        workspace: Uuid,
        task: Uuid,
        change: &DatasetMutation,
    ) -> Result<Value, String>;
    fn environment_applied(
        &self,
        workspace: Uuid,
        id: Uuid,
        revision: i64,
        source: i64,
        snapshot: i64,
    ) -> Result<(), String>;
    fn environment_failed(&self, workspace: Uuid, id: Uuid, error: &str) -> Result<(), String>;
}
