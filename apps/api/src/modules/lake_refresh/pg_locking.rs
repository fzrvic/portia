use super::locking::*;
use sqlx::PgPool;
use uuid::Uuid;
pub struct PostgresWorkspaceLockGuard {
    transaction: sqlx::Transaction<'static, sqlx::Postgres>,
}

#[async_trait::async_trait]
impl WorkspaceLockGuard for PostgresWorkspaceLockGuard {
    async fn release(self: Box<Self>) -> Result<(), String> {
        self.transaction.rollback().await.map_err(|e| e.to_string())
    }
}

#[derive(Clone)]
pub struct PostgresWorkspaceLockManager {
    pool: PgPool,
}

impl PostgresWorkspaceLockManager {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl WorkspaceLockManager for PostgresWorkspaceLockManager {
    async fn acquire_workspace_lock(
        &self,
        workspace_id: Uuid,
    ) -> Result<Box<dyn WorkspaceLockGuard>, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(workspace_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Box::new(PostgresWorkspaceLockGuard { transaction: tx }))
    }
}
