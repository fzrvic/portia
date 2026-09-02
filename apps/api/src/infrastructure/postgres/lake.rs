use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    application::ports::lake::LakeRepository,
    domain::{
        data_schema::RelationSchema,
        lake::{
            LakeChangeEvent, LakeChangeType, LakeProducer, LakeProducerType, LakeTable,
            LakeTableName, LakeTableStatus,
        },
    },
    infrastructure::postgres::lake_change_outbox::PostgresLakeChangeOutboxRepository,
};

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

impl LakeTableRow {
    pub fn to_domain(self, origin: Option<LakeProducer>) -> Result<LakeTable, String> {
        let name = LakeTableName::new(&self.name)?;
        let schema =
            RelationSchema::from_lake_schema(&self.name, self.row_count, &self.schema_json)?;
        let status: LakeTableStatus = self.status.parse()?;
        let origin = origin.unwrap_or_else(|| {
            if let Some(raw_file_id) = self.raw_file_id {
                LakeProducer::RawFile { raw_file_id }
            } else {
                LakeProducer::QueryExport {
                    execution_id: Uuid::nil(),
                    source_table_name: self.source_table_name.clone(),
                }
            }
        });
        Ok(LakeTable::new(
            self.id,
            self.workspace_id,
            name,
            schema,
            origin,
            self.row_count,
            status,
            self.created_at,
        ))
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

impl LakeTableOriginRow {
    pub fn to_domain_producer(&self) -> Result<LakeProducer, String> {
        let ptype: LakeProducerType = self.producer_type.parse()?;
        match ptype {
            LakeProducerType::RawFile => Ok(LakeProducer::RawFile {
                raw_file_id: self.producer_id.unwrap_or_default(),
            }),
            LakeProducerType::Query => Ok(LakeProducer::QueryExport {
                execution_id: self.producer_id.unwrap_or_default(),
                source_table_name: self.source_relation.clone(),
            }),
            LakeProducerType::DbtModel => Ok(LakeProducer::DbtModel {
                project_id: None,
                model_id: self.producer_id,
                revision_id: self.producer_revision_id,
                materialization_run_id: self.materialization_run_id,
                source_relation: self.source_relation.clone(),
            }),
            LakeProducerType::Dataset => Ok(LakeProducer::RawFile {
                raw_file_id: self.producer_id.unwrap_or_default(),
            }),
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
    async fn list_lake_tables(&self, workspace_id: Uuid) -> Result<Vec<LakeTable>, String> {
        let rows = sqlx::query_as::<_, LakeTableRow>(
            "SELECT * FROM lake_tables WHERE workspace_id = $1 ORDER BY name",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        rows.into_iter().map(|r| r.to_domain(None)).collect()
    }

    async fn is_raw_asset_referenced(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<bool, String> {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM lake_tables lt JOIN raw_files rf ON rf.id = lt.raw_file_id WHERE lt.workspace_id = $1 AND rf.raw_asset_id = $2)",
        )
        .bind(workspace_id)
        .bind(asset_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn find_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeTable>, String> {
        let row = sqlx::query_as::<_, LakeTableRow>(
            "SELECT * FROM lake_tables WHERE id = $1 AND workspace_id = $2",
        )
        .bind(table_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        row.map(|r| r.to_domain(None)).transpose()
    }

    async fn find_lake_table_origin(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeProducer>, String> {
        let origin_row = sqlx::query_as::<_, LakeTableOriginRow>(
            "SELECT o.* FROM lake_table_origins o INNER JOIN lake_tables t ON t.id = o.lake_table_id WHERE o.lake_table_id = $1 AND t.workspace_id = $2",
        )
        .bind(table_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        origin_row.map(|r| r.to_domain_producer()).transpose()
    }

    async fn lake_table_name_exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, String> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(1) FROM lake_tables WHERE workspace_id = $1 AND name = $2",
        )
        .bind(workspace_id)
        .bind(name)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(count > 0)
    }

    async fn cleanup_query_table(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
        table_name: &str,
    ) -> Result<(), String> {
        let mut transaction = self.pool.begin().await.map_err(|e| e.to_string())?;

        let table_id: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM lake_tables WHERE workspace_id = $1 AND name = $2")
                .bind(workspace_id)
                .bind(table_name)
                .fetch_optional(&mut *transaction)
                .await
                .map_err(|e| e.to_string())?;

        if let Some(id) = table_id {
            sqlx::query("DELETE FROM lake_table_origins WHERE lake_table_id = $1")
                .bind(id)
                .execute(&mut *transaction)
                .await
                .map_err(|e| e.to_string())?;

            sqlx::query("DELETE FROM lake_tables WHERE id = $1")
                .bind(id)
                .execute(&mut *transaction)
                .await
                .map_err(|e| e.to_string())?;
        }

        sqlx::query("DELETE FROM raw_files WHERE raw_asset_id = $1")
            .bind(asset_id)
            .execute(&mut *transaction)
            .await
            .map_err(|e| e.to_string())?;

        sqlx::query("DELETE FROM raw_assets WHERE id = $1")
            .bind(asset_id)
            .execute(&mut *transaction)
            .await
            .map_err(|e| e.to_string())?;

        transaction.commit().await.map_err(|e| e.to_string())?;
        Ok(())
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
    ) -> Result<LakeTable, String> {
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
        .bind(&table_name)
        .bind(row_count)
        .bind(&schema_json)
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
        PostgresLakeChangeOutboxRepository::record_event_conn(
            &mut transaction,
            &LakeChangeEvent::new(
                workspace_id,
                Some(lake_table_row.id),
                LakeChangeType::Created,
                LakeProducerType::Query,
                Some(asset_id),
                None,
                None,
            ),
        )
        .await?;

        transaction.commit().await.map_err(|e| e.to_string())?;
        let origin = LakeProducer::QueryExport {
            execution_id,
            source_table_name: lake_table_row.source_table_name.clone(),
        };
        lake_table_row.to_domain(Some(origin))
    }

    async fn register_raw_file_table(
        &self,
        workspace_id: Uuid,
        raw_file_id: Uuid,
        name: &str,
        source_table_name: Option<&str>,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTable, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let table_row: Option<LakeTableRow> = sqlx::query_as(
            "INSERT INTO lake_tables (workspace_id,raw_file_id,source_table_name,name,row_count,schema_json) VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (workspace_id,name) DO UPDATE SET row_count=EXCLUDED.row_count, schema_json=EXCLUDED.schema_json, source_table_name=EXCLUDED.source_table_name WHERE lake_tables.raw_file_id=EXCLUDED.raw_file_id RETURNING *",
        )
        .bind(workspace_id)
        .bind(raw_file_id)
        .bind(source_table_name)
        .bind(name)
        .bind(row_count)
        .bind(&schema_json)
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
            LakeChangeType::Replaced
        } else {
            LakeChangeType::Created
        };

        sqlx::query(
            "INSERT INTO lake_table_origins (lake_table_id,producer_type,producer_id,source_relation) VALUES ($1,'RAW_FILE',$2,$3) ON CONFLICT (lake_table_id) DO UPDATE SET producer_type='RAW_FILE',producer_id=EXCLUDED.producer_id,producer_revision_id=NULL,materialization_run_id=NULL,source_relation=EXCLUDED.source_relation",
        )
        .bind(table_row.id)
        .bind(raw_file_id)
        .bind(source_table_name)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        PostgresLakeChangeOutboxRepository::record_event_conn(
            &mut tx,
            &LakeChangeEvent::new(
                workspace_id,
                Some(table_row.id),
                change_type,
                LakeProducerType::RawFile,
                Some(raw_file_id),
                None,
                None,
            ),
        )
        .await?;

        tx.commit().await.map_err(|e| e.to_string())?;
        let origin = LakeProducer::RawFile { raw_file_id };
        table_row.to_domain(Some(origin))
    }

    async fn delete_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Result<(), String>, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;

        let table_row = sqlx::query_as::<_, LakeTableRow>(
            "SELECT * FROM lake_tables WHERE id = $1 AND workspace_id = $2",
        )
        .bind(table_id)
        .bind(workspace_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        match table_row {
            Some(_) => {}
            None => return Ok(Err("Lake table not found".to_string())),
        }

        sqlx::query("DELETE FROM lake_table_origins WHERE lake_table_id = $1")
            .bind(table_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

        sqlx::query("DELETE FROM lake_tables WHERE id = $1 AND workspace_id = $2")
            .bind(table_id)
            .bind(workspace_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        PostgresLakeChangeOutboxRepository::record_event_conn(
            &mut tx,
            &LakeChangeEvent::new(
                workspace_id,
                Some(table_id),
                LakeChangeType::Deleted,
                LakeProducerType::Dataset,
                None,
                None,
                None,
            ),
        )
        .await?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(Ok(()))
    }

    async fn get_completed_query_execution_info(
        &self,
        workspace_id: Uuid,
        execution_id: Uuid,
    ) -> Result<Option<(String, String, String, Option<Uuid>)>, String> {
        let row: Option<(String, String, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT status, export_path, source_table_name, target_table_id FROM query_executions WHERE id = $1 AND workspace_id = $2",
        )
        .bind(execution_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(row)
    }

    async fn verify_lake_tables_exist(
        &self,
        workspace_id: Uuid,
        table_ids: &[Uuid],
    ) -> Result<bool, String> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(1) FROM lake_tables WHERE workspace_id = $1 AND id = ANY($2)",
        )
        .bind(workspace_id)
        .bind(table_ids)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(count == table_ids.len() as i64)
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
    ) -> Result<LakeTable, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        let table_row: LakeTableRow = sqlx::query_as("INSERT INTO lake_tables (workspace_id,raw_file_id,source_table_name,name,row_count,schema_json) VALUES ($1,NULL,$2,$3,$4,$5) ON CONFLICT (workspace_id,name) DO UPDATE SET raw_file_id=NULL,source_table_name=EXCLUDED.source_table_name,row_count=EXCLUDED.row_count,schema_json=EXCLUDED.schema_json,status='READY' RETURNING *")
            .bind(workspace_id).bind(source_relation).bind(name).bind(row_count).bind(&schema_json).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?;
        sqlx::query("INSERT INTO lake_table_origins (lake_table_id,producer_type,producer_id,producer_revision_id,materialization_run_id,source_relation) VALUES ($1,'DBT_MODEL',$2,$3,$4,$5) ON CONFLICT (lake_table_id) DO UPDATE SET producer_type='DBT_MODEL',producer_id=EXCLUDED.producer_id,producer_revision_id=EXCLUDED.producer_revision_id,materialization_run_id=EXCLUDED.materialization_run_id,source_relation=EXCLUDED.source_relation")
            .bind(table_row.id).bind(model_id).bind(revision_id).bind(run_id).bind(source_relation).execute(&mut *tx).await.map_err(|e| e.to_string())?;
        PostgresLakeChangeOutboxRepository::record_event_conn(
            &mut tx,
            &LakeChangeEvent::new(
                workspace_id,
                Some(table_row.id),
                LakeChangeType::Materialized,
                LakeProducerType::DbtModel,
                Some(model_id),
                Some(revision_id),
                Some(run_id),
            ),
        )
        .await?;
        tx.commit().await.map_err(|e| e.to_string())?;
        let origin = LakeProducer::DbtModel {
            project_id: None,
            model_id: Some(model_id),
            revision_id: Some(revision_id),
            materialization_run_id: Some(run_id),
            source_relation: Some(source_relation.to_string()),
        };
        table_row.to_domain(Some(origin))
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{LakeTableOriginRow, LakeTableRow};
    use crate::domain::lake::LakeProducerType;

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

        let table = table_row.to_domain(None).unwrap();
        assert_eq!(table.id, id);
        assert_eq!(table.name.as_str(), "customers");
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

        let origin = origin_row.to_domain_producer().unwrap();
        assert_eq!(origin.producer_type(), LakeProducerType::DbtModel);
    }
}
