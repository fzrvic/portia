use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::ports::lake::{LakeRepository, LakeTableOriginRecord, LakeTableRecord};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct LakeTableRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub raw_file_id: Option<Uuid>,
    pub source_table_name: Option<String>,
    pub name: String,
    pub row_count: i64,
    pub schema_json: serde_json::Value,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

impl From<LakeTableRow> for LakeTableRecord {
    fn from(row: LakeTableRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            raw_file_id: row.raw_file_id,
            source_table_name: row.source_table_name,
            name: row.name,
            row_count: row.row_count,
            schema_json: row.schema_json,
            status: row.status,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct LakeTableOriginRow {
    pub lake_table_id: Uuid,
    pub producer_type: String,
    pub producer_id: Option<Uuid>,
    pub producer_revision_id: Option<Uuid>,
    pub materialization_run_id: Option<Uuid>,
    pub source_relation: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl From<LakeTableOriginRow> for LakeTableOriginRecord {
    fn from(row: LakeTableOriginRow) -> Self {
        Self {
            lake_table_id: row.lake_table_id,
            producer_type: row.producer_type,
            producer_id: row.producer_id,
            producer_revision_id: row.producer_revision_id,
            materialization_run_id: row.materialization_run_id,
            source_relation: row.source_relation,
            created_at: row.created_at,
        }
    }
}

#[derive(Clone)]
pub struct PostgresLakeRepository {
    pool: PgPool,
}

impl PostgresLakeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl LakeRepository for PostgresLakeRepository {
    async fn list_lake_tables(&self, workspace_id: Uuid) -> Result<Vec<LakeTableRecord>, String> {
        let rows = sqlx::query_as::<_, LakeTableRow>(
            "SELECT * FROM lake_tables WHERE workspace_id = $1 ORDER BY name",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn find_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeTableRecord>, String> {
        let row = sqlx::query_as::<_, LakeTableRow>(
            "SELECT * FROM lake_tables WHERE id = $1 AND workspace_id = $2",
        )
        .bind(table_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn find_lake_table_origin(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeTableOriginRecord>, String> {
        let row = sqlx::query_as::<_, LakeTableOriginRow>(
            "SELECT o.* FROM lake_table_origins o JOIN lake_tables lt ON lt.id=o.lake_table_id WHERE lt.workspace_id=$1 AND o.lake_table_id=$2",
        )
        .bind(workspace_id)
        .bind(table_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(row.map(Into::into))
    }

    async fn verify_lake_tables_exist(
        &self,
        workspace_id: Uuid,
        table_ids: &[Uuid],
    ) -> Result<bool, String> {
        if table_ids.is_empty() {
            return Ok(true);
        }
        let found: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM lake_tables WHERE workspace_id = $1 AND id = ANY($2)",
        )
        .bind(workspace_id)
        .bind(table_ids)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(found == table_ids.len() as i64)
    }

    async fn lake_table_name_exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, String> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM lake_tables WHERE workspace_id = $1 AND name = $2)",
        )
        .bind(workspace_id)
        .bind(name)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn create_lake_table_from_query_parquet(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
        file_id: Uuid,
        table_name: String,
        parquet_path_str: String,
        execution_id: Uuid,
        file_size: i64,
        source_table_name: Option<String>,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTableRecord, String> {
        let mut transaction = self.pool.begin().await.map_err(|e| e.to_string())?;
        sqlx::query(
            "INSERT INTO raw_assets (id, workspace_id, name, description, source_type, original_path, metadata) VALUES ($1, $2, $3, $4, 'QUERY', $5, $6)"
        )
        .bind(asset_id)
        .bind(workspace_id)
        .bind(&table_name)
        .bind(Some("Created from a completed SQL query"))
        .bind(&parquet_path_str)
        .bind(serde_json::json!({"execution_id": execution_id}))
        .execute(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;

        sqlx::query(
            "INSERT INTO raw_files (id, raw_asset_id, relative_path, format, size_bytes) VALUES ($1, $2, $3, 'PARQUET', $4)"
        )
        .bind(file_id)
        .bind(asset_id)
        .bind(format!("{table_name}.parquet"))
        .bind(file_size)
        .execute(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;

        let lake_table_row = sqlx::query_as::<_, LakeTableRow>(
            "INSERT INTO lake_tables (workspace_id, raw_file_id, source_table_name, name, row_count, schema_json) VALUES ($1,$2,$3,$4,$5,$6) RETURNING *"
        )
        .bind(workspace_id)
        .bind(file_id)
        .bind(source_table_name)
        .bind(table_name)
        .bind(row_count)
        .bind(schema_json)
        .fetch_one(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;

        sqlx::query(
            "INSERT INTO lake_table_origins (lake_table_id,producer_type,producer_id,source_relation) VALUES ($1,'QUERY',$2,$3)",
        )
        .bind(lake_table_row.id)
        .bind(asset_id)
        .bind(lake_table_row.source_table_name.as_deref())
        .execute(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;
        sqlx::query(
            "INSERT INTO lake_change_outbox (workspace_id,lake_table_id,change_type,producer_type,producer_id) VALUES ($1,$2,'CREATED','QUERY',$3)",
        )
        .bind(workspace_id)
        .bind(lake_table_row.id)
        .bind(asset_id)
        .execute(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;

        transaction.commit().await.map_err(|e| e.to_string())?;
        Ok(lake_table_row.into())
    }

    async fn register_raw_file_table(
        &self,
        workspace_id: Uuid,
        raw_file_id: Uuid,
        name: &str,
        source_table_name: Option<&str>,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTableRecord, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let table_row: Option<LakeTableRow> = sqlx::query_as(
            "INSERT INTO lake_tables (workspace_id,raw_file_id,source_table_name,name,row_count,schema_json) VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (workspace_id,name) DO UPDATE SET row_count=EXCLUDED.row_count, schema_json=EXCLUDED.schema_json, source_table_name=EXCLUDED.source_table_name WHERE lake_tables.raw_file_id=EXCLUDED.raw_file_id RETURNING *",
        )
        .bind(workspace_id)
        .bind(raw_file_id)
        .bind(source_table_name)
        .bind(name)
        .bind(row_count)
        .bind(schema_json)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        let table_row = table_row.ok_or_else(|| "Lake table name already exists".to_string())?;

        let change_type = if sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM lake_table_origins WHERE lake_table_id=$1)",
        )
        .bind(table_row.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?
        {
            "REPLACED"
        } else {
            "CREATED"
        };
        sqlx::query("INSERT INTO lake_table_origins (lake_table_id,producer_type,producer_id,source_relation) VALUES ($1,'RAW_FILE',$2,$3) ON CONFLICT (lake_table_id) DO UPDATE SET producer_type='RAW_FILE',producer_id=EXCLUDED.producer_id,producer_revision_id=NULL,materialization_run_id=NULL,source_relation=EXCLUDED.source_relation")
            .bind(table_row.id)
            .bind(raw_file_id)
            .bind(source_table_name)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("INSERT INTO lake_change_outbox (workspace_id,lake_table_id,change_type,producer_type,producer_id) VALUES ($1,$2,$3,'RAW_FILE',$4)")
            .bind(workspace_id)
            .bind(table_row.id)
            .bind(change_type)
            .bind(raw_file_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(table_row.into())
    }

    async fn cleanup_query_table(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
        table_name: &str,
    ) -> Result<(), String> {
        let _ = sqlx::query("DELETE FROM lake_tables WHERE workspace_id=$1 AND name=$2")
            .bind(workspace_id)
            .bind(table_name)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        let _ = sqlx::query("DELETE FROM raw_assets WHERE id=$1")
            .bind(asset_id)
            .execute(&self.pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn delete_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        let is_referenced = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM dataset_tables dt JOIN datasets d ON d.id=dt.dataset_id WHERE d.workspace_id=$1 AND dt.lake_table_id=$2)"
        )
        .bind(workspace_id)
        .bind(table_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        if is_referenced {
            return Ok(Err("Lake table is used by a dataset".to_string()));
        }

        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let origin: Option<(String, Option<Uuid>, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT producer_type,producer_id,producer_revision_id,materialization_run_id FROM lake_table_origins WHERE lake_table_id=$1",
        )
        .bind(table_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        sqlx::query("DELETE FROM lake_tables WHERE id = $1 AND workspace_id=$2")
            .bind(table_id)
            .bind(workspace_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        let (producer_type, producer_id, producer_revision_id, materialization_run_id) =
            origin.unwrap_or_else(|| ("UNKNOWN".to_string(), None, None, None));
        sqlx::query("INSERT INTO lake_change_outbox (workspace_id,lake_table_id,change_type,producer_type,producer_id,producer_revision_id,materialization_run_id) VALUES ($1,NULL,'DELETED',$2,$3,$4,$5)")
            .bind(workspace_id)
            .bind(producer_type)
            .bind(producer_id)
            .bind(producer_revision_id)
            .bind(materialization_run_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;

        Ok(Ok(()))
    }

    async fn get_completed_query_execution_info(
        &self,
        workspace_id: Uuid,
        execution_id: Uuid,
    ) -> Result<Option<(String, String, String, Option<Uuid>)>, String> {
        sqlx::query_as(
            "SELECT sql_text,status,purpose,environment_id FROM query_executions WHERE id = $1 AND workspace_id = $2"
        )
        .bind(execution_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn register_dbt_materialization(
        &self,
        workspace_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
        run_id: Uuid,
        name: &str,
        source_relation: &str,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTableRecord, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let table_row: LakeTableRow = sqlx::query_as("INSERT INTO lake_tables (workspace_id,raw_file_id,source_table_name,name,row_count,schema_json) VALUES ($1,NULL,$2,$3,$4,$5) ON CONFLICT (workspace_id,name) DO UPDATE SET raw_file_id=NULL,source_table_name=EXCLUDED.source_table_name,row_count=EXCLUDED.row_count,schema_json=EXCLUDED.schema_json,status='READY' RETURNING *")
            .bind(workspace_id).bind(source_relation).bind(name).bind(row_count).bind(schema_json).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?;
        sqlx::query("INSERT INTO lake_table_origins (lake_table_id,producer_type,producer_id,producer_revision_id,materialization_run_id,source_relation) VALUES ($1,'DBT_MODEL',$2,$3,$4,$5) ON CONFLICT (lake_table_id) DO UPDATE SET producer_type='DBT_MODEL',producer_id=EXCLUDED.producer_id,producer_revision_id=EXCLUDED.producer_revision_id,materialization_run_id=EXCLUDED.materialization_run_id,source_relation=EXCLUDED.source_relation")
            .bind(table_row.id).bind(model_id).bind(revision_id).bind(run_id).bind(source_relation).execute(&mut *tx).await.map_err(|e| e.to_string())?;
        sqlx::query("INSERT INTO lake_change_outbox (workspace_id,lake_table_id,change_type,producer_type,producer_id,producer_revision_id,materialization_run_id) VALUES ($1,$2,'MATERIALIZED','DBT_MODEL',$3,$4,$5)")
            .bind(workspace_id).bind(table_row.id).bind(model_id).bind(revision_id).bind(run_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(table_row.into())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{LakeTableOriginRecord, LakeTableOriginRow, LakeTableRecord, LakeTableRow};

    #[test]
    fn row_mapping_maps_all_fields_with_nulls_and_timestamps() {
        let id = Uuid::new_v4();
        let workspace_id = Uuid::new_v4();
        let now = Utc.with_ymd_and_hms(2026, 8, 28, 12, 0, 0).unwrap();

        let table_row = LakeTableRow {
            id,
            workspace_id,
            raw_file_id: None,
            source_table_name: Some("source".to_string()),
            name: "customers".to_string(),
            row_count: 100,
            schema_json: serde_json::json!([{"name": "id", "type": "INTEGER"}]),
            status: "READY".to_string(),
            created_at: now,
        };

        let table: LakeTableRecord = table_row.into();
        assert_eq!(table.id, id);
        assert_eq!(table.name, "customers");
        assert_eq!(table.row_count, 100);

        let origin_row = LakeTableOriginRow {
            lake_table_id: id,
            producer_type: "DBT_MODEL".to_string(),
            producer_id: Some(id),
            producer_revision_id: None,
            materialization_run_id: None,
            source_relation: Some("public.customers".to_string()),
            created_at: now,
        };

        let origin: LakeTableOriginRecord = origin_row.into();
        assert_eq!(origin.lake_table_id, id);
        assert_eq!(origin.producer_type, "DBT_MODEL");
    }
}
