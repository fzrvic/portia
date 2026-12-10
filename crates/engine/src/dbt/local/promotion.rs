use crate::local_runtime::cancellation::Cancellation;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use uuid::Uuid;
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromotionIdentity {
    pub task_id: Uuid,
    pub project_id: Uuid,
    pub revision_id: Uuid,
    pub model_id: Uuid,
    pub model_name: String,
}
pub trait LocalDbtPromotion: Send + Sync {
    fn promote(
        &self,
        active: &Path,
        staged: &Path,
        identity: &PromotionIdentity,
        cancellation: &Cancellation,
    ) -> Result<Value, String>;
    fn receipt(&self, active: &Path, identity: &PromotionIdentity)
        -> Result<Option<Value>, String>;
}
