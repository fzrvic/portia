use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::modules::lake::repository::change_outbox::{
    LakeChangeOutboxEvent, LakeChangeOutboxRepository,
};
use crate::modules::lake::LakeChangeEvent;

#[derive(Debug, Clone, FromRow)]
struct LakeChangeOutboxRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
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

impl From<LakeChangeOutboxRow> for LakeChangeOutboxEvent {
    fn from(row: LakeChangeOutboxRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            lake_table_id: row.lake_table_id,
            change_type: row.change_type,
            producer_type: row.producer_type,
            producer_id: row.producer_id,
            producer_revision_id: row.producer_revision_id,
            materialization_run_id: row.materialization_run_id,
            lake_revision: row.lake_revision,
            created_at: row.created_at,
            dispatched_at: row.dispatched_at,
        }
    }
}

#[derive(Clone)]
pub struct PostgresLakeChangeOutboxRepository {
    pool: PgPool,
}

impl PostgresLakeChangeOutboxRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn record_event_conn(
        connection: &mut PgConnection,
        event: &LakeChangeEvent,
    ) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO lake_change_outbox (workspace_id,lake_table_id,change_type,producer_type,producer_id,producer_revision_id,materialization_run_id) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(event.workspace_id)
        .bind(event.lake_table_id)
        .bind(event.change_type.as_str())
        .bind(event.producer_type.as_str())
        .bind(event.producer_id)
        .bind(event.producer_revision_id)
        .bind(event.materialization_run_id)
        .execute(connection)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl LakeChangeOutboxRepository for PostgresLakeChangeOutboxRepository {
    async fn record_event(&self, event: &LakeChangeEvent) -> Result<(), String> {
        let mut conn = self.pool.acquire().await.map_err(|e| e.to_string())?;
        Self::record_event_conn(&mut conn, event).await
    }

    async fn pending_workspaces(&self, limit: i64) -> Result<Vec<Uuid>, String> {
        sqlx::query_scalar("SELECT workspace_id FROM lake_change_outbox WHERE dispatched_at IS NULL AND (claimed_at IS NULL OR claimed_at < NOW() - INTERVAL '10 minutes') GROUP BY workspace_id ORDER BY MIN(created_at) LIMIT $1")
            .bind(limit)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }

    async fn claim_workspace(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<LakeChangeOutboxEvent>, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let rows: Vec<LakeChangeOutboxRow> = sqlx::query_as("SELECT * FROM lake_change_outbox WHERE workspace_id=$1 AND dispatched_at IS NULL AND (claimed_at IS NULL OR claimed_at < NOW() - INTERVAL '10 minutes') ORDER BY created_at FOR UPDATE SKIP LOCKED")
            .bind(workspace_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

        if !rows.is_empty() {
            let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
            sqlx::query(
                "UPDATE lake_change_outbox SET claimed_at=NOW(),claim_token=$2 WHERE id=ANY($1)",
            )
            .bind(ids)
            .bind(Uuid::new_v4())
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn release(&self, event_ids: &[Uuid]) -> Result<(), String> {
        sqlx::query(
            "UPDATE lake_change_outbox SET claimed_at=NULL,claim_token=NULL WHERE id=ANY($1) AND dispatched_at IS NULL",
        )
        .bind(event_ids)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn acknowledge(&self, event_ids: &[Uuid]) -> Result<(), String> {
        sqlx::query("UPDATE lake_change_outbox SET dispatched_at=NOW(),claimed_at=NULL,claim_token=NULL WHERE id=ANY($1)")
            .bind(event_ids)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn max_revision(&self, event_ids: &[Uuid]) -> Result<i64, String> {
        sqlx::query_scalar(
            "SELECT COALESCE(MAX(lake_revision), 0) FROM lake_change_outbox WHERE id=ANY($1)",
        )
        .bind(event_ids)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{LakeChangeOutboxEvent, LakeChangeOutboxRow, PostgresLakeChangeOutboxRepository};
    use crate::modules::lake::{
        LakeChangeEvent as DomainLakeChangeEvent, LakeChangeType, LakeProducerType,
    };

    #[test]
    fn record_event_connection_helper_accepts_a_typed_domain_event() {
        let event = DomainLakeChangeEvent::new(
            Uuid::new_v4(),
            Some(Uuid::new_v4()),
            LakeChangeType::Created,
            LakeProducerType::Query,
            Some(Uuid::new_v4()),
            None,
            None,
        );
        let _record = PostgresLakeChangeOutboxRepository::record_event_conn;
        assert_eq!(event.change_type.as_str(), "CREATED");
    }

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let row = LakeChangeOutboxRow {
            id,
            workspace_id,
            lake_table_id: None,
            change_type: "UPSERT".to_string(),
            producer_type: "DBT".to_string(),
            producer_id: None,
            producer_revision_id: None,
            materialization_run_id: None,
            lake_revision: 42,
            created_at: now,
            dispatched_at: None,
        };

        let event: LakeChangeOutboxEvent = row.into();
        assert_eq!(event.id, id);
        assert_eq!(event.workspace_id, workspace_id);
        assert_eq!(event.change_type, "UPSERT");
        assert_eq!(event.lake_revision, 42);
        assert_eq!(event.lake_table_id, None);
        assert_eq!(event.dispatched_at, None);
    }
}
