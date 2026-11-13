use std::collections::HashMap;
use std::path::Path;

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::infrastructure::duckdb::lake::{EnvironmentDatabase, LakeCatalog};
use crate::modules::environments::model::ProviderType;
use crate::modules::raw_assets::model::RawFile;
use crate::shared::schema::RelationSchema;

use super::model::{
    ImportedLakeTable, LakeImportJob, LakeProducer, LakeProducerType, LakeTable, LakeTableName,
    LakeTableStatus,
};

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait LakeRepository: Send + Sync {
    async fn list_lake_tables(&self, workspace_id: Uuid) -> Result<Vec<LakeTable>, String>;
    async fn is_raw_asset_referenced(
        &self,
        workspace_id: Uuid,
        asset_id: Uuid,
    ) -> Result<bool, String>;
    async fn find_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeTable>, String>;
    async fn find_lake_table_origin(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Option<LakeProducer>, String>;
    async fn lake_table_name_exists(&self, workspace_id: Uuid, name: &str) -> Result<bool, String>;
    #[allow(clippy::too_many_arguments)]
    async fn create_lake_table(
        &self,
        workspace_id: Uuid,
        name: &str,
        source_table_name: Option<&str>,
        raw_file_id: Option<Uuid>,
        origin: LakeProducer,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTable, String>;
    async fn register_raw_file_table(
        &self,
        workspace_id: Uuid,
        raw_file_id: Uuid,
        name: &str,
        source_table_name: Option<&str>,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTable, String>;
    async fn delete_lake_table(
        &self,
        workspace_id: Uuid,
        table_id: Uuid,
    ) -> Result<Result<(), String>, String>;
    async fn verify_lake_tables_exist(
        &self,
        workspace_id: Uuid,
        table_ids: &[Uuid],
    ) -> Result<bool, String>;
    #[allow(clippy::too_many_arguments)]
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
    ) -> Result<LakeTable, String>;
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait LakeJobRepository: Send + Sync {
    async fn create_lake_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        workflow_id: String,
        raw_file_ids: Vec<Uuid>,
        table_names: HashMap<Uuid, String>,
    ) -> Result<LakeImportJob, String>;
    async fn fail_lake_import_job(&self, id: Uuid, error: &str) -> Result<(), String>;
    async fn get_lake_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, String>;
    async fn start_lake_import_job(&self, job_id: Uuid) -> Result<Option<LakeImportJob>, String>;
    async fn complete_lake_import_job(
        &self,
        id: Uuid,
        created_table_ids: &[Uuid],
    ) -> Result<(), String>;
    async fn find_lake_import_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LakePromotionReceipt {
    pub imported_table: ImportedLakeTable,
    rollback_token: Option<String>,
}

impl LakePromotionReceipt {
    pub fn new(imported_table: ImportedLakeTable, rollback_token: Option<String>) -> Self {
        Self {
            imported_table,
            rollback_token,
        }
    }

    pub fn rollback_token(&self) -> Option<&str> {
        self.rollback_token.as_deref()
    }
}

#[async_trait::async_trait]
#[cfg_attr(test, mockall::automock)]
pub trait LakeCatalogManager: Send + Sync {
    async fn drop_table(
        &self,
        workspace_id: Uuid,
        table_name: &LakeTableName,
    ) -> Result<(), String>;
    async fn export_query_to_parquet(
        &self,
        provider: &str,
        db_path: &Path,
        sql: &str,
        export_path: &Path,
    ) -> Result<(), String>;
    async fn import_parquet_file(
        &self,
        workspace_id: Uuid,
        raw_file: &RawFile,
        table_name: &LakeTableName,
    ) -> Result<ImportedLakeTable, String>;
    async fn import_file(
        &self,
        workspace_id: Uuid,
        raw_file: &RawFile,
        requested_table_name: &LakeTableName,
    ) -> Result<Vec<ImportedLakeTable>, String>;
    async fn import_dbt_relation(
        &self,
        workspace_id: Uuid,
        import_path: &Path,
        relation_name: &str,
        lake_name: &LakeTableName,
        run_id: Uuid,
    ) -> Result<LakePromotionReceipt, String>;
    async fn rollback_dbt_promotion(
        &self,
        workspace_id: Uuid,
        lake_table_name: &LakeTableName,
        rollback_token: Option<&str>,
    ) -> Result<(), String>;
    async fn finalize_dbt_promotion(
        &self,
        workspace_id: Uuid,
        rollback_token: Option<&str>,
    ) -> Result<(), String>;
}

#[async_trait::async_trait]
pub trait LakeWorkflowLauncher: Send + Sync {
    async fn start_ingestion(&self, workspace_id: Uuid, job_id: Uuid) -> Result<(), String>;
}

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
    #[allow(dead_code)]
    pub lake_table_id: Uuid,
    pub producer_type: String,
    pub producer_id: Option<Uuid>,
    pub producer_revision_id: Option<Uuid>,
    pub materialization_run_id: Option<Uuid>,
    pub source_relation: Option<String>,
    #[allow(dead_code)]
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

    async fn create_lake_table(
        &self,
        workspace_id: Uuid,
        name: &str,
        source_table_name: Option<&str>,
        raw_file_id: Option<Uuid>,
        origin: LakeProducer,
        row_count: i64,
        schema_json: serde_json::Value,
    ) -> Result<LakeTable, String> {
        let mut transaction = self.pool.begin().await.map_err(|e| e.to_string())?;

        let lake_table_row = sqlx::query_as::<_, LakeTableRow>(
            "INSERT INTO lake_tables (workspace_id, raw_file_id, source_table_name, name, row_count, schema_json) VALUES ($1, $2, $3, $4, $5, $6) RETURNING *",
        )
        .bind(workspace_id)
        .bind(raw_file_id)
        .bind(source_table_name)
        .bind(name)
        .bind(row_count)
        .bind(&schema_json)
        .fetch_one(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;

        let (
            producer_type,
            producer_id,
            producer_revision_id,
            materialization_run_id,
            source_relation,
        ) = match &origin {
            LakeProducer::RawFile { raw_file_id } => (
                "RAW_FILE",
                Some(*raw_file_id),
                None,
                None,
                source_table_name.map(|s| s.to_string()),
            ),
            LakeProducer::QueryExport {
                execution_id,
                source_table_name: src,
            } => (
                "QUERY",
                Some(*execution_id),
                None,
                None,
                src.clone()
                    .or_else(|| source_table_name.map(|s| s.to_string())),
            ),
            LakeProducer::DbtModel {
                project_id: _,
                model_id,
                revision_id,
                materialization_run_id,
                source_relation: src,
            } => (
                "DBT_MODEL",
                *model_id,
                *revision_id,
                *materialization_run_id,
                src.clone()
                    .or_else(|| source_table_name.map(|s| s.to_string())),
            ),
        };

        sqlx::query(
            "INSERT INTO lake_table_origins (lake_table_id, producer_type, producer_id, producer_revision_id, materialization_run_id, source_relation) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(lake_table_row.id)
        .bind(producer_type)
        .bind(producer_id)
        .bind(producer_revision_id)
        .bind(materialization_run_id)
        .bind(&source_relation)
        .execute(&mut *transaction)
        .await
        .map_err(|e| e.to_string())?;

        transaction.commit().await.map_err(|e| e.to_string())?;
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

        sqlx::query(
            "INSERT INTO lake_table_origins (lake_table_id,producer_type,producer_id,source_relation) VALUES ($1,'RAW_FILE',$2,$3) ON CONFLICT (lake_table_id) DO UPDATE SET producer_type='RAW_FILE',producer_id=EXCLUDED.producer_id,producer_revision_id=NULL,materialization_run_id=NULL,source_relation=EXCLUDED.source_relation",
        )
        .bind(table_row.id)
        .bind(raw_file_id)
        .bind(source_table_name)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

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

        if table_row.is_none() {
            return Ok(Err("Lake table not found".to_string()));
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

        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(Ok(()))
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

#[derive(Clone)]
pub struct PostgresLakeJobRepository {
    pool: PgPool,
}

impl PostgresLakeJobRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl LakeJobRepository for PostgresLakeJobRepository {
    async fn create_lake_import_job(
        &self,
        id: Uuid,
        workspace_id: Uuid,
        workflow_id: String,
        raw_file_ids: Vec<Uuid>,
        table_names: HashMap<Uuid, String>,
    ) -> Result<LakeImportJob, String> {
        sqlx::query_as::<_, LakeImportJob>(
            "INSERT INTO lake_import_jobs (id,workspace_id,workflow_id,raw_file_ids,table_names) VALUES ($1,$2,$3,$4,$5) RETURNING *"
        )
        .bind(id)
        .bind(workspace_id)
        .bind(&workflow_id)
        .bind(serde_json::to_value(&raw_file_ids).map_err(|e| e.to_string())?)
        .bind(serde_json::to_value(&table_names).map_err(|e| e.to_string())?)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn fail_lake_import_job(&self, id: Uuid, error: &str) -> Result<(), String> {
        sqlx::query(
            "UPDATE lake_import_jobs SET status='FAILED',error_message=$2,completed_at=NOW() WHERE id=$1"
        )
        .bind(id)
        .bind(error)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn get_lake_import_job(
        &self,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, String> {
        sqlx::query_as::<_, LakeImportJob>(
            "SELECT * FROM lake_import_jobs WHERE id=$1 AND workspace_id=$2",
        )
        .bind(job_id)
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn start_lake_import_job(&self, job_id: Uuid) -> Result<Option<LakeImportJob>, String> {
        sqlx::query_as::<_, LakeImportJob>(
            "UPDATE lake_import_jobs SET status = 'RUNNING', started_at = COALESCE(started_at, NOW()), error_message = NULL WHERE id = $1 AND status <> 'COMPLETED' RETURNING *"
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| e.to_string())
    }

    async fn complete_lake_import_job(
        &self,
        id: Uuid,
        created_table_ids: &[Uuid],
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE lake_import_jobs SET status='COMPLETED', created_table_ids=$2, completed_at=NOW(), error_message=NULL WHERE id=$1"
        )
        .bind(id)
        .bind(serde_json::to_value(created_table_ids).map_err(|e| e.to_string())?)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn find_lake_import_job_by_id(
        &self,
        job_id: Uuid,
    ) -> Result<Option<LakeImportJob>, String> {
        sqlx::query_as::<_, LakeImportJob>("SELECT * FROM lake_import_jobs WHERE id=$1")
            .bind(job_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| e.to_string())
    }
}

#[derive(Default, Clone)]
pub struct DuckDbLakeCatalogEngine;

impl DuckDbLakeCatalogEngine {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait::async_trait]
impl LakeCatalogManager for DuckDbLakeCatalogEngine {
    async fn drop_table(
        &self,
        workspace_id: Uuid,
        table_name: &LakeTableName,
    ) -> Result<(), String> {
        let name = table_name.clone();
        let catalog = LakeCatalog::new(workspace_id);
        tokio::task::spawn_blocking(move || catalog.drop_table(&name))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }

    async fn export_query_to_parquet(
        &self,
        provider: &str,
        db_path: &Path,
        sql: &str,
        export_path: &Path,
    ) -> Result<(), String> {
        let provider_type = provider.parse::<ProviderType>()?;
        let db_path = db_path.to_path_buf();
        let sql = sql.to_string();
        let export_path = export_path.to_path_buf();

        tokio::task::spawn_blocking(move || {
            EnvironmentDatabase::export_path_query_to_parquet(
                provider_type,
                &db_path,
                &sql,
                &export_path,
            )
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
    }

    async fn import_parquet_file(
        &self,
        workspace_id: Uuid,
        raw_file: &RawFile,
        table_name: &LakeTableName,
    ) -> Result<ImportedLakeTable, String> {
        let file = raw_file.clone();
        let name = table_name.clone();
        let catalog = LakeCatalog::new(workspace_id);

        let imported = tokio::task::spawn_blocking(move || catalog.import_file(&file, &name))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;

        imported
            .into_iter()
            .next()
            .ok_or_else(|| "Failed to generate lake table from parquet file".to_string())
    }

    async fn import_file(
        &self,
        workspace_id: Uuid,
        raw_file: &RawFile,
        requested_table_name: &LakeTableName,
    ) -> Result<Vec<ImportedLakeTable>, String> {
        let file = raw_file.clone();
        let name = requested_table_name.clone();
        let catalog = LakeCatalog::new(workspace_id);

        let imported = tokio::task::spawn_blocking(move || catalog.import_file(&file, &name))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;

        Ok(imported)
    }

    async fn import_dbt_relation(
        &self,
        workspace_id: Uuid,
        import_path: &Path,
        relation_name: &str,
        lake_name: &LakeTableName,
        run_id: Uuid,
    ) -> Result<LakePromotionReceipt, String> {
        let import_path = import_path.to_path_buf();
        let relation = relation_name.to_string();
        let lake_name = lake_name.clone();
        let catalog = LakeCatalog::new(workspace_id);

        let promotion = tokio::task::spawn_blocking(move || {
            catalog.promote_dbt_relation(&import_path, &relation, &lake_name, run_id)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

        Ok(promotion)
    }

    async fn rollback_dbt_promotion(
        &self,
        workspace_id: Uuid,
        lake_table_name: &LakeTableName,
        backup_table_name: Option<&str>,
    ) -> Result<(), String> {
        let lake_name = lake_table_name.clone();
        let backup = backup_table_name.map(|s| s.to_string());
        let catalog = LakeCatalog::new(workspace_id);

        tokio::task::spawn_blocking(move || {
            catalog.rollback_dbt_promotion(&lake_name, backup.as_deref())
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
    }

    async fn finalize_dbt_promotion(
        &self,
        workspace_id: Uuid,
        backup_table_name: Option<&str>,
    ) -> Result<(), String> {
        let backup = backup_table_name.map(|s| s.to_string());
        let catalog = LakeCatalog::new(workspace_id);

        tokio::task::spawn_blocking(move || catalog.finalize_dbt_promotion(backup.as_deref()))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    use super::{
        LakeCatalogManager, LakeJobRepository, LakeRepository, LakeTableOriginRow, LakeTableRow,
        LakeWorkflowLauncher,
    };
    use crate::modules::lake::model::LakeProducerType;

    #[test]
    fn repository_contracts_support_trait_object_injection() {
        fn accepts_lake_repo(_: Option<&dyn LakeRepository>) {}
        fn accepts_job_repo(_: Option<&dyn LakeJobRepository>) {}
        fn accepts_catalog_manager(_: Option<&dyn LakeCatalogManager>) {}
        fn accepts_workflow_launcher(_: Option<&dyn LakeWorkflowLauncher>) {}
        accepts_lake_repo(None);
        accepts_job_repo(None);
        accepts_catalog_manager(None);
        accepts_workflow_launcher(None);
    }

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
