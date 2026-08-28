use crate::workflows::workspace_lake_refresh::WorkspaceLakeRefreshInput;

/// Application port for starting the asynchronous workspace Lake refresh use case.
/// Temporal is one adapter; application coordination does not depend on it.
#[async_trait::async_trait]
pub trait WorkspaceLakeRefreshStarter: Send + Sync {
    async fn start_workspace_lake_refresh(
        &self,
        input: WorkspaceLakeRefreshInput,
    ) -> Result<String, String>;
}
