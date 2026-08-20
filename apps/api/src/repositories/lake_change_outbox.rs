use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct LakeChangeOutboxEvent {
    pub id: Uuid,
    pub workspace_id: Uuid,
    /// Deletion events retain producer lineage after the Lake table no longer exists.
    pub lake_table_id: Option<Uuid>,
    pub change_type: String,
    pub producer_type: String,
    pub producer_id: Option<Uuid>,
    pub producer_revision_id: Option<Uuid>,
    pub materialization_run_id: Option<Uuid>,
    pub lake_revision: i64,
    pub created_at: DateTime<Utc>,
    pub dispatched_at: Option<DateTime<Utc>>,
}
#[async_trait::async_trait]
pub trait LakeChangeOutboxRepository: Send + Sync {
    async fn pending_workspaces(&self, limit: i64) -> Result<Vec<Uuid>, sqlx::Error>;
    async fn claim_workspace(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<LakeChangeOutboxEvent>, sqlx::Error>;
    /// Releases events when a competing dispatcher already owns an active refresh job.
    async fn release(&self, event_ids: &[Uuid]) -> Result<(), sqlx::Error>;
    async fn acknowledge(&self, event_ids: &[Uuid]) -> Result<(), sqlx::Error>;
    async fn max_revision(&self, event_ids: &[Uuid]) -> Result<i64, sqlx::Error>;
}
#[derive(Clone)]
pub struct PostgresLakeChangeOutboxRepository {
    pool: PgPool,
}
impl PostgresLakeChangeOutboxRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}
#[async_trait::async_trait]
impl LakeChangeOutboxRepository for PostgresLakeChangeOutboxRepository {
    async fn pending_workspaces(&self, limit: i64) -> Result<Vec<Uuid>, sqlx::Error> {
        sqlx::query_scalar("SELECT workspace_id FROM lake_change_outbox WHERE dispatched_at IS NULL AND (claimed_at IS NULL OR claimed_at < NOW() - INTERVAL '10 minutes') GROUP BY workspace_id ORDER BY MIN(created_at) LIMIT $1").bind(limit).fetch_all(&self.pool).await
    }
    async fn claim_workspace(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<LakeChangeOutboxEvent>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let events: Vec<LakeChangeOutboxEvent> = sqlx::query_as("SELECT * FROM lake_change_outbox WHERE workspace_id=$1 AND dispatched_at IS NULL AND (claimed_at IS NULL OR claimed_at < NOW() - INTERVAL '10 minutes') ORDER BY created_at FOR UPDATE SKIP LOCKED").bind(workspace_id).fetch_all(&mut *tx).await?;
        if !events.is_empty() {
            let ids: Vec<Uuid> = events.iter().map(|event| event.id).collect();
            sqlx::query(
                "UPDATE lake_change_outbox SET claimed_at=NOW(),claim_token=$2 WHERE id=ANY($1)",
            )
            .bind(ids)
            .bind(Uuid::new_v4())
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(events)
    }
    async fn release(&self, event_ids: &[Uuid]) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE lake_change_outbox SET claimed_at=NULL,claim_token=NULL WHERE id=ANY($1) AND dispatched_at IS NULL",
        )
        .bind(event_ids)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
    async fn acknowledge(&self, event_ids: &[Uuid]) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE lake_change_outbox SET dispatched_at=NOW(),claimed_at=NULL,claim_token=NULL WHERE id=ANY($1)").bind(event_ids).execute(&self.pool).await?;
        Ok(())
    }
    async fn max_revision(&self, event_ids: &[Uuid]) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT COALESCE(MAX(lake_revision), 0) FROM lake_change_outbox WHERE id=ANY($1)",
        )
        .bind(event_ids)
        .fetch_one(&self.pool)
        .await
    }
}
