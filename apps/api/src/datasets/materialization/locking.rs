use uuid::Uuid;
/// Application port for acquiring advisory lock during workspace lake refresh.
#[async_trait::async_trait]
pub trait WorkspaceLockGuard: Send + Sync {
    async fn release(self: Box<Self>) -> Result<(), String>;
}

/// Application port for acquiring advisory lock during workspace lake refresh.
#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait WorkspaceLockManager: Send + Sync {
    async fn acquire_workspace_lock(
        &self,
        workspace_id: Uuid,
    ) -> Result<Box<dyn WorkspaceLockGuard>, String>;
}
