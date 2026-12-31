use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use chrono::{Duration, Utc};
use portia_api::datasets::materialization::repository::PostgresWorkspaceLakeRefreshRepository;
use portia_api::datasets::materialization::{LakeRefreshScope, WorkspaceLakeRefreshRepository};
use portia_api::datasets::repository::{DatasetJobRepository, PostgresDatasetJobRepository};
use portia_api::dbt::repository::{DbtMaterializationRepository, PostgresDbtMaterializationRepository};
use portia_api::lake::repository::{LakeJobRepository, PostgresLakeJobRepository};
use portia_api::query_execution::repository::{
    PostgresQueryExecutionRepository, QueryExecutionRepository,
};
use portia_api::raw_assets::repository::{
    GoogleDriveJobRepository, PostgresGoogleDriveJobRepository, PostgresRawJobRepository,
    PostgresUrlJobRepository, RawJobRepository, UrlJobRepository,
};
use portia_api::raw_assets::url::model::{NewUrlImport, UrlImportIdentity};
use portia_api::temporal::pg_dispatch::PostgresWorkflowDispatchOutboxRepository;
use portia_api::temporal::routing::{
    DispatchOrchestrator, WorkflowRoute, WorkflowRouter, PYTHON_TASK_QUEUE, RUST_TASK_QUEUE,
};
use portia_api::temporal::task_dispatch::{
    DispatchStatus, WorkflowDispatchEnvelope, WorkflowDispatchOutboxRepository,
};
use portia_api::temporal::task_identity::DurableTaskKind;
use reqwest::Url;
use serde_json::json;
use sqlx::migrate::Migrator;
use sqlx::PgPool;
use uuid::Uuid;

static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

struct SwitchableRouter {
    route: RwLock<WorkflowRoute>,
}

impl SwitchableRouter {
    fn new(route: WorkflowRoute) -> Self {
        Self {
            route: RwLock::new(route),
        }
    }

    fn set_route(&self, route: WorkflowRoute) {
        *self.route.write().unwrap() = route;
    }
}

impl WorkflowRouter for SwitchableRouter {
    fn route(&self, _kind: DurableTaskKind, _workspace_id: Uuid) -> WorkflowRoute {
        self.route.read().unwrap().clone()
    }
}

struct SeededFixtures {
    workspace_id: Uuid,
    environment_id: Uuid,
    raw_file_id: Uuid,
    lake_table_id: Uuid,
    dbt_project_id: Uuid,
    dbt_revision_id: Uuid,
    dbt_model_id: Uuid,
}

async fn seed_workspace(pool: &PgPool, label: &str) -> Uuid {
    let user_id = Uuid::new_v4();
    let workspace_id = Uuid::new_v4();
    let suffix = Uuid::new_v4().simple();
    sqlx::query("INSERT INTO users (id, email, name) VALUES ($1, $2, $3)")
        .bind(user_id)
        .bind(format!("{label}-{suffix}@example.com"))
        .bind(format!("User {label}"))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO workspaces (id, user_id, name, slug) VALUES ($1, $2, $3, $4)")
        .bind(workspace_id)
        .bind(user_id)
        .bind(format!("Workspace {label}"))
        .bind(format!("ws-{label}-{suffix}"))
        .execute(pool)
        .await
        .unwrap();
    workspace_id
}

async fn seed_all(pool: &PgPool, label: &str) -> SeededFixtures {
    let workspace_id = seed_workspace(pool, label).await;
    let environment_id = Uuid::new_v4();
    let raw_asset_id = Uuid::new_v4();
    let raw_file_id = Uuid::new_v4();
    let lake_table_id = Uuid::new_v4();
    let dbt_project_id = Uuid::new_v4();
    let dbt_revision_id = Uuid::new_v4();
    let dbt_model_id = Uuid::new_v4();

    sqlx::query(
        "INSERT INTO data_environments (id, workspace_id, name, provider_type, engine_type, storage_type, config)
         VALUES ($1, $2, 'default', 'LOCAL', 'DUCKDB', 'BACKEND_FILE', '{}'::jsonb)",
    )
    .bind(environment_id)
    .bind(workspace_id)
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO raw_assets (id, workspace_id, name, source_type, original_path)
         VALUES ($1, $2, 'asset', 'UPLOAD', 'raw/data.csv')",
    )
    .bind(raw_asset_id)
    .bind(workspace_id)
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO raw_files (id, raw_asset_id, relative_path, format, size_bytes)
         VALUES ($1, $2, 'data.csv', 'csv', 128)",
    )
    .bind(raw_file_id)
    .bind(raw_asset_id)
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO lake_tables (id, workspace_id, raw_file_id, name)
         VALUES ($1, $2, $3, 'orders_raw')",
    )
    .bind(lake_table_id)
    .bind(workspace_id)
    .bind(raw_file_id)
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO dbt_projects (id, workspace_id, name)
         VALUES ($1, $2, 'analytics')",
    )
    .bind(dbt_project_id)
    .bind(workspace_id)
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO dbt_project_revisions (id, project_id, revision_number, storage_prefix, status)
         VALUES ($1, $2, 1, 'dbt/rev-1', 'PUBLISHED')",
    )
    .bind(dbt_revision_id)
    .bind(dbt_project_id)
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO dbt_models (id, project_id, name, path, lake_table_name)
         VALUES ($1, $2, 'orders', 'models/orders.sql', 'orders_model')",
    )
    .bind(dbt_model_id)
    .bind(dbt_project_id)
    .execute(pool)
    .await
    .unwrap();

    SeededFixtures {
        workspace_id,
        environment_id,
        raw_file_id,
        lake_table_id,
        dbt_project_id,
        dbt_revision_id,
        dbt_model_id,
    }
}

fn new_url_import(workspace_id: Uuid, job_id: Uuid) -> NewUrlImport {
    NewUrlImport {
        identity: UrlImportIdentity {
            workspace_id,
            job_id,
        },
        execution_url: Url::parse("https://example.com/data.csv").unwrap(),
        source_host: "example.com".to_string(),
        requested_name: Some("URL Dataset".to_string()),
        description: Some("Atomic test".to_string()),
        file_name: Some("data.csv".to_string()),
        max_bytes: 1024,
    }
}

async fn count_rows(pool: &PgPool, table: &str, workspace_id: Uuid) -> i64 {
    let sql = format!("SELECT COUNT(*) FROM {table} WHERE workspace_id = $1");
    sqlx::query_scalar(&sql)
        .bind(workspace_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn outbox_rows(pool: &PgPool, kind: DurableTaskKind, task_id: Uuid) -> Vec<WorkflowDispatchEnvelope> {
    let rows: Vec<(Uuid, String, Uuid, Uuid, String, i32, String, String, serde_json::Value, String, i32)> =
        sqlx::query_as(
            "SELECT id, task_kind, task_id, workspace_id, workflow_id, schema_version,
                    orchestrator, task_queue, command_payload, status, attempt
             FROM workflow_dispatch_outbox
             WHERE task_kind = $1 AND task_id = $2",
        )
        .bind(kind.as_str())
        .bind(task_id)
        .fetch_all(pool)
        .await
        .unwrap();

    let now = Utc::now();
    rows.into_iter()
        .map(|row| WorkflowDispatchEnvelope {
            id: row.0,
            task_kind: row.1.parse().unwrap(),
            task_id: row.2,
            workspace_id: row.3,
            workflow_id: row.4,
            schema_version: row.5,
            orchestrator: row.6.parse().unwrap(),
            task_queue: row.7,
            command_payload: row.8,
            status: row.9.parse().unwrap(),
            attempt: row.10,
            next_attempt_at: now,
            leased_until: None,
            error_message: None,
            created_at: now,
            updated_at: now,
        })
        .collect()
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "requires PostgreSQL with permission to create an isolated test database"]
async fn all_eight_workflows_atomically_persist_and_rollback_on_forced_enqueue_failure(
    pool: PgPool,
) {
    let fx = seed_all(&pool, "atomic").await;
    let query_repo = PostgresQueryExecutionRepository::new(pool.clone());
    let kaggle_repo = PostgresRawJobRepository::new(pool.clone());
    let gdrive_repo = PostgresGoogleDriveJobRepository::new(pool.clone());
    let url_repo = PostgresUrlJobRepository::new(pool.clone());
    let lake_repo = PostgresLakeJobRepository::new(pool.clone());
    let dataset_repo = PostgresDatasetJobRepository::new(pool.clone());
    let refresh_repo = PostgresWorkspaceLakeRefreshRepository::new(pool.clone());
    let dbt_repo = PostgresDbtMaterializationRepository::new(pool.clone());

    let query_id = Uuid::new_v4();
    query_repo
        .submit(
            query_id,
            fx.workspace_id,
            fx.environment_id,
            "DUCKDB",
            "/tmp/test.duckdb",
            "SELECT 1",
            "EDITOR",
        )
        .await
        .unwrap();

    let kaggle_id = Uuid::new_v4();
    kaggle_repo
        .create_kaggle_import_job(
            kaggle_id,
            fx.workspace_id,
            "owner/dataset",
            "data.csv",
            "Kaggle Data",
            None,
            json!({"provider": "kaggle", "source_key": "owner/dataset/data.csv"}),
            1024,
        )
        .await
        .unwrap();

    let gdrive_id = Uuid::new_v4();
    gdrive_repo
        .create_google_drive_import_job(
            gdrive_id,
            fx.workspace_id,
            "drive-file-1",
            "data.csv",
            "Drive Data",
            None,
            json!({"provider": "gdrive"}),
            1024,
        )
        .await
        .unwrap();

    let url_id = Uuid::new_v4();
    url_repo
        .create_with_dispatch(new_url_import(fx.workspace_id, url_id))
        .await
        .unwrap();

    let lake_id = Uuid::new_v4();
    let mut table_names = HashMap::new();
    table_names.insert(fx.raw_file_id, "orders_ingested".to_string());
    lake_repo
        .create_lake_import_job(
            lake_id,
            fx.workspace_id,
            DurableTaskKind::LakeIngestion.format_workflow_id(lake_id),
            vec![fx.raw_file_id],
            table_names.clone(),
        )
        .await
        .unwrap();

    let dataset_id = Uuid::new_v4();
    dataset_repo
        .create_reconciliation_job(
            dataset_id,
            fx.workspace_id,
            Uuid::new_v4(),
            "CREATE",
            Some("orders_dataset".to_string()),
            None,
            vec![fx.lake_table_id],
            DurableTaskKind::DatasetReconciliation.format_workflow_id(dataset_id),
        )
        .await
        .unwrap();

    let refresh_id = Uuid::new_v4();
    let refresh_wf_id = DurableTaskKind::WorkspaceLakeRefresh.format_workflow_id(refresh_id);
    refresh_repo
        .create_or_find_active(
            fx.workspace_id,
            refresh_id,
            &refresh_wf_id,
            &[Uuid::new_v4()],
            &LakeRefreshScope::FullWorkspace,
        )
        .await
        .unwrap();

    let dbt_id = Uuid::new_v4();
    let dbt_wf_id = DurableTaskKind::DbtMaterialization.format_workflow_id(dbt_id);
    dbt_repo
        .create(
            dbt_id,
            fx.workspace_id,
            fx.dbt_project_id,
            fx.dbt_revision_id,
            fx.dbt_model_id,
            &dbt_wf_id,
        )
        .await
        .unwrap();

    for (kind, task_id) in [
        (DurableTaskKind::QueryExecution, query_id),
        (DurableTaskKind::KaggleRawImport, kaggle_id),
        (DurableTaskKind::GoogleDriveRawImport, gdrive_id),
        (DurableTaskKind::UrlRawImport, url_id),
        (DurableTaskKind::LakeIngestion, lake_id),
        (DurableTaskKind::DatasetReconciliation, dataset_id),
        (DurableTaskKind::WorkspaceLakeRefresh, refresh_id),
        (DurableTaskKind::DbtMaterialization, dbt_id),
    ] {
        let rows = outbox_rows(&pool, kind, task_id).await;
        assert_eq!(rows.len(), 1, "expected 1 outbox row for {kind}");
        assert_eq!(rows[0].schema_version, 1);
        assert_eq!(rows[0].workflow_id, kind.format_workflow_id(task_id));
        assert_eq!(rows[0].orchestrator, DispatchOrchestrator::Rust);
        assert_eq!(rows[0].task_queue, RUST_TASK_QUEUE);
    }

    // Use a separate workspace so active-uniqueness indexes on refresh/dbt do not mask rollback.
    let fx2 = seed_all(&pool, "rollback").await;
    sqlx::query(
        "ALTER TABLE workflow_dispatch_outbox
         ADD CONSTRAINT fixture_reject_all_outbox_inserts
         CHECK (task_id = '00000000-0000-0000-0000-000000000000'::uuid) NOT VALID",
    )
    .execute(&pool)
    .await
    .unwrap();

    let mut table_names2 = HashMap::new();
    table_names2.insert(fx2.raw_file_id, "orders_ingested_2".to_string());

    assert!(query_repo
        .submit(
            Uuid::new_v4(),
            fx2.workspace_id,
            fx2.environment_id,
            "DUCKDB",
            "/tmp/test.duckdb",
            "SELECT 2",
            "EDITOR",
        )
        .await
        .is_err());
    assert!(kaggle_repo
        .create_kaggle_import_job(
            Uuid::new_v4(),
            fx2.workspace_id,
            "owner/dataset",
            "data.csv",
            "Kaggle Data",
            None,
            json!({"provider": "kaggle", "source_key": "owner/dataset/data.csv"}),
            1024,
        )
        .await
        .is_err());
    assert!(gdrive_repo
        .create_google_drive_import_job(
            Uuid::new_v4(),
            fx2.workspace_id,
            "drive-file-2",
            "data.csv",
            "Drive Data",
            None,
            json!({"provider": "gdrive"}),
            1024,
        )
        .await
        .is_err());
    assert!(url_repo
        .create_with_dispatch(new_url_import(fx2.workspace_id, Uuid::new_v4()))
        .await
        .is_err());
    let lake_id2 = Uuid::new_v4();
    assert!(lake_repo
        .create_lake_import_job(
            lake_id2,
            fx2.workspace_id,
            DurableTaskKind::LakeIngestion.format_workflow_id(lake_id2),
            vec![fx2.raw_file_id],
            table_names2,
        )
        .await
        .is_err());
    let dataset_id2 = Uuid::new_v4();
    assert!(dataset_repo
        .create_reconciliation_job(
            dataset_id2,
            fx2.workspace_id,
            Uuid::new_v4(),
            "CREATE",
            Some("orders_dataset_2".to_string()),
            None,
            vec![fx2.lake_table_id],
            DurableTaskKind::DatasetReconciliation.format_workflow_id(dataset_id2),
        )
        .await
        .is_err());
    let refresh_id2 = Uuid::new_v4();
    assert!(refresh_repo
        .create_or_find_active(
            fx2.workspace_id,
            refresh_id2,
            &DurableTaskKind::WorkspaceLakeRefresh.format_workflow_id(refresh_id2),
            &[Uuid::new_v4()],
            &LakeRefreshScope::FullWorkspace,
        )
        .await
        .is_err());
    let dbt_id2 = Uuid::new_v4();
    assert!(dbt_repo
        .create(
            dbt_id2,
            fx2.workspace_id,
            fx2.dbt_project_id,
            fx2.dbt_revision_id,
            fx2.dbt_model_id,
            &DurableTaskKind::DbtMaterialization.format_workflow_id(dbt_id2),
        )
        .await
        .is_err());

    for table in [
        "query_executions",
        "dataset_import_jobs",
        "google_drive_import_jobs",
        "url_import_jobs",
        "lake_import_jobs",
        "dataset_reconciliation_jobs",
        "workspace_lake_refresh_jobs",
        "dbt_materialization_runs",
        "workflow_dispatch_outbox",
    ] {
        assert_eq!(
            count_rows(&pool, table, fx2.workspace_id).await,
            0,
            "forced enqueue failure must roll back {table}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "requires PostgreSQL with permission to create an isolated test database"]
async fn retried_request_for_same_task_keeps_one_workflow_id_and_queue_across_flag_changes(
    pool: PgPool,
) {
    let fx = seed_all(&pool, "retry").await;
    let other_ws = seed_workspace(&pool, "retry-other").await;
    let router = Arc::new(SwitchableRouter::new(WorkflowRoute::rust()));
    let outbox = PostgresWorkflowDispatchOutboxRepository::new(pool.clone());

    let query_repo = PostgresQueryExecutionRepository::with_router(pool.clone(), router.clone());
    let kaggle_repo = PostgresRawJobRepository::with_router(pool.clone(), router.clone());
    let gdrive_repo = PostgresGoogleDriveJobRepository::with_router(pool.clone(), router.clone());
    let url_repo = PostgresUrlJobRepository::with_router(pool.clone(), router.clone());
    let lake_repo = PostgresLakeJobRepository::with_router(pool.clone(), router.clone());
    let dataset_repo = PostgresDatasetJobRepository::with_router(pool.clone(), router.clone());
    let refresh_repo =
        PostgresWorkspaceLakeRefreshRepository::with_router(pool.clone(), router.clone());
    let dbt_repo = PostgresDbtMaterializationRepository::with_router(pool.clone(), router.clone());

    let mut table_names = HashMap::new();
    table_names.insert(fx.raw_file_id, "orders_retry".to_string());

    // First create Rust-routed tasks, flip to Python, then retry with the same IDs.
    let q_rust = Uuid::new_v4();
    let k_rust = Uuid::new_v4();
    let g_rust = Uuid::new_v4();
    let u_rust = Uuid::new_v4();
    let l_rust = Uuid::new_v4();
    let d_rust = Uuid::new_v4();
    let r_rust = Uuid::new_v4();
    let b_rust = Uuid::new_v4();
    let ds_id = Uuid::new_v4();
    let ev_id = Uuid::new_v4();

    query_repo.submit(q_rust, fx.workspace_id, fx.environment_id, "DUCKDB", "/tmp/a.duckdb", "SELECT 1", "EDITOR").await.unwrap();
    kaggle_repo.create_kaggle_import_job(k_rust, fx.workspace_id, "o/d", "a.csv", "A", None, json!({"source_key": "k"}), 10).await.unwrap();
    gdrive_repo.create_google_drive_import_job(g_rust, fx.workspace_id, "f1", "a.csv", "A", None, json!({}), 10).await.unwrap();
    url_repo.create_with_dispatch(new_url_import(fx.workspace_id, u_rust)).await.unwrap();
    lake_repo.create_lake_import_job(l_rust, fx.workspace_id, DurableTaskKind::LakeIngestion.format_workflow_id(l_rust), vec![fx.raw_file_id], table_names.clone()).await.unwrap();
    dataset_repo.create_reconciliation_job(d_rust, fx.workspace_id, ds_id, "CREATE", Some("ds".to_string()), None, vec![fx.lake_table_id], DurableTaskKind::DatasetReconciliation.format_workflow_id(d_rust)).await.unwrap();
    refresh_repo.create_or_find_active(fx.workspace_id, r_rust, &DurableTaskKind::WorkspaceLakeRefresh.format_workflow_id(r_rust), &[ev_id], &LakeRefreshScope::FullWorkspace).await.unwrap();
    dbt_repo.create(b_rust, fx.workspace_id, fx.dbt_project_id, fx.dbt_revision_id, fx.dbt_model_id, &DurableTaskKind::DbtMaterialization.format_workflow_id(b_rust)).await.unwrap();

    router.set_route(WorkflowRoute::python_default());

    query_repo.submit(q_rust, fx.workspace_id, fx.environment_id, "DUCKDB", "/tmp/a.duckdb", "SELECT 1", "EDITOR").await.unwrap();
    kaggle_repo.create_kaggle_import_job(k_rust, fx.workspace_id, "o/d", "a.csv", "A", None, json!({"source_key": "k"}), 10).await.unwrap();
    gdrive_repo.create_google_drive_import_job(g_rust, fx.workspace_id, "f1", "a.csv", "A", None, json!({}), 10).await.unwrap();
    url_repo.create_with_dispatch(new_url_import(fx.workspace_id, u_rust)).await.unwrap();
    lake_repo.create_lake_import_job(l_rust, fx.workspace_id, DurableTaskKind::LakeIngestion.format_workflow_id(l_rust), vec![fx.raw_file_id], table_names.clone()).await.unwrap();
    dataset_repo.create_reconciliation_job(d_rust, fx.workspace_id, ds_id, "CREATE", Some("ds".to_string()), None, vec![fx.lake_table_id], DurableTaskKind::DatasetReconciliation.format_workflow_id(d_rust)).await.unwrap();
    refresh_repo.create_or_find_active(fx.workspace_id, r_rust, &DurableTaskKind::WorkspaceLakeRefresh.format_workflow_id(r_rust), &[ev_id], &LakeRefreshScope::FullWorkspace).await.unwrap();
    dbt_repo.create(b_rust, fx.workspace_id, fx.dbt_project_id, fx.dbt_revision_id, fx.dbt_model_id, &DurableTaskKind::DbtMaterialization.format_workflow_id(b_rust)).await.unwrap();

    for (kind, task_id) in [
        (DurableTaskKind::QueryExecution, q_rust),
        (DurableTaskKind::KaggleRawImport, k_rust),
        (DurableTaskKind::GoogleDriveRawImport, g_rust),
        (DurableTaskKind::UrlRawImport, u_rust),
        (DurableTaskKind::LakeIngestion, l_rust),
        (DurableTaskKind::DatasetReconciliation, d_rust),
        (DurableTaskKind::WorkspaceLakeRefresh, r_rust),
        (DurableTaskKind::DbtMaterialization, b_rust),
    ] {
        let rows = outbox_rows(&pool, kind, task_id).await;
        assert_eq!(rows.len(), 1, "retry must keep single outbox row for {kind}");
        assert_eq!(rows[0].workflow_id, kind.format_workflow_id(task_id));
        assert_eq!(rows[0].orchestrator, DispatchOrchestrator::Rust);
        assert_eq!(rows[0].task_queue, RUST_TASK_QUEUE);
    }

    // Cross-workspace retry with an existing task ID must fail.
    assert!(query_repo.submit(q_rust, other_ws, fx.environment_id, "DUCKDB", "/tmp/a.duckdb", "SELECT 1", "EDITOR").await.is_err());
    assert!(kaggle_repo.create_kaggle_import_job(k_rust, other_ws, "o/d", "a.csv", "A", None, json!({"source_key": "k"}), 10).await.is_err());
    assert!(gdrive_repo.create_google_drive_import_job(g_rust, other_ws, "f1", "a.csv", "A", None, json!({}), 10).await.is_err());
    assert!(url_repo.create_with_dispatch(new_url_import(other_ws, u_rust)).await.is_err());
    assert!(lake_repo.create_lake_import_job(l_rust, other_ws, DurableTaskKind::LakeIngestion.format_workflow_id(l_rust), vec![fx.raw_file_id], table_names).await.is_err());
    assert!(dataset_repo.create_reconciliation_job(d_rust, other_ws, ds_id, "CREATE", Some("ds".to_string()), None, vec![fx.lake_table_id], DurableTaskKind::DatasetReconciliation.format_workflow_id(d_rust)).await.is_err());
    assert!(refresh_repo.create_or_find_active(other_ws, r_rust, &DurableTaskKind::WorkspaceLakeRefresh.format_workflow_id(r_rust), &[ev_id], &LakeRefreshScope::FullWorkspace).await.is_err());
    assert!(dbt_repo.create(b_rust, other_ws, fx.dbt_project_id, fx.dbt_revision_id, fx.dbt_model_id, &DurableTaskKind::DbtMaterialization.format_workflow_id(b_rust)).await.is_err());

    // Now create a Python-routed task, flip back to Rust, retry, and verify record_retry preserves route.
    let q_py = Uuid::new_v4();
    query_repo.submit(q_py, fx.workspace_id, fx.environment_id, "DUCKDB", "/tmp/b.duckdb", "SELECT 9", "EDITOR").await.unwrap();
    router.set_route(WorkflowRoute::rust());
    query_repo.submit(q_py, fx.workspace_id, fx.environment_id, "DUCKDB", "/tmp/b.duckdb", "SELECT 9", "EDITOR").await.unwrap();

    let py_rows = outbox_rows(&pool, DurableTaskKind::QueryExecution, q_py).await;
    assert_eq!(py_rows.len(), 1);
    assert_eq!(py_rows[0].orchestrator, DispatchOrchestrator::Python);
    assert_eq!(py_rows[0].task_queue, PYTHON_TASK_QUEUE);

    let leased = outbox
        .lease_batch(DispatchOrchestrator::Python, PYTHON_TASK_QUEUE, 1, 60)
        .await
        .unwrap();
    assert_eq!(leased[0].id, py_rows[0].id);
    outbox
        .record_retry(leased[0].id, leased[0].attempt, "transient error", Utc::now() + Duration::seconds(5))
        .await
        .unwrap();
    let after_retry = outbox
        .find_by_task(DurableTaskKind::QueryExecution, q_py)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after_retry.status, DispatchStatus::Pending);
    assert_eq!(after_retry.orchestrator, DispatchOrchestrator::Python);
    assert_eq!(after_retry.task_queue, PYTHON_TASK_QUEUE);
    assert_eq!(after_retry.workflow_id, DurableTaskKind::QueryExecution.format_workflow_id(q_py));
}

#[sqlx::test(migrations = false)]
#[ignore = "requires PostgreSQL with permission to create an isolated test database"]
async fn pre_migration_pending_and_leased_rows_are_rust_owned_and_python_rows_excluded(
    pool: PgPool,
) {
    let pre_0034 = Migrator {
        migrations: Cow::Owned(
            MIGRATIONS
                .iter()
                .filter(|m| m.version < 34)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    pre_0034.run(&pool).await.unwrap();

    let workspace_id = seed_workspace(&pool, "pre-mig").await;
    let pending_legacy_id = Uuid::new_v4();
    let pending_legacy_task = Uuid::new_v4();
    let expired_legacy_id = Uuid::new_v4();
    let expired_legacy_task = Uuid::new_v4();
    let active_legacy_id = Uuid::new_v4();
    let active_legacy_task = Uuid::new_v4();

    sqlx::query(
        "INSERT INTO workflow_dispatch_outbox
         (id, task_kind, task_id, workspace_id, workflow_id, command_payload, status, attempt, leased_until)
         VALUES
         ($1, 'query_execution', $2, $7, $8, '{}'::jsonb, 'PENDING', 0, NULL),
         ($3, 'query_execution', $4, $7, $9, '{}'::jsonb, 'LEASED', 1, NOW() - INTERVAL '10 seconds'),
         ($5, 'query_execution', $6, $7, $10, '{}'::jsonb, 'LEASED', 1, NOW() + INTERVAL '120 seconds')",
    )
    .bind(pending_legacy_id)
    .bind(pending_legacy_task)
    .bind(expired_legacy_id)
    .bind(expired_legacy_task)
    .bind(active_legacy_id)
    .bind(active_legacy_task)
    .bind(workspace_id)
    .bind(DurableTaskKind::QueryExecution.format_workflow_id(pending_legacy_task))
    .bind(DurableTaskKind::QueryExecution.format_workflow_id(expired_legacy_task))
    .bind(DurableTaskKind::QueryExecution.format_workflow_id(active_legacy_task))
    .execute(&pool)
    .await
    .unwrap();

    // Apply 0034_workflow_dispatch_routing.sql.
    MIGRATIONS.run(&pool).await.unwrap();

    let outbox = PostgresWorkflowDispatchOutboxRepository::new(pool.clone());
    for task_id in [pending_legacy_task, expired_legacy_task, active_legacy_task] {
        let row = outbox
            .find_by_task(DurableTaskKind::QueryExecution, task_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.orchestrator, DispatchOrchestrator::Rust);
        assert_eq!(row.task_queue, RUST_TASK_QUEUE);
    }

    let py_pending_id = Uuid::new_v4();
    let py_pending_task = Uuid::new_v4();
    let py_expired_id = Uuid::new_v4();
    let py_expired_task = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO workflow_dispatch_outbox
         (id, task_kind, task_id, workspace_id, workflow_id, orchestrator, task_queue, command_payload, status, attempt, leased_until)
         VALUES
         ($1, 'query_execution', $2, $5, $6, 'python', $8, '{}'::jsonb, 'PENDING', 0, NULL),
         ($3, 'query_execution', $4, $5, $7, 'python', $8, '{}'::jsonb, 'LEASED', 1, NOW() - INTERVAL '10 seconds')",
    )
    .bind(py_pending_id)
    .bind(py_pending_task)
    .bind(py_expired_id)
    .bind(py_expired_task)
    .bind(workspace_id)
    .bind(DurableTaskKind::QueryExecution.format_workflow_id(py_pending_task))
    .bind(DurableTaskKind::QueryExecution.format_workflow_id(py_expired_task))
    .bind(PYTHON_TASK_QUEUE)
    .execute(&pool)
    .await
    .unwrap();

    let rust_batch = outbox
        .lease_batch(DispatchOrchestrator::Rust, RUST_TASK_QUEUE, 50, 60)
        .await
        .unwrap();
    let rust_ids: HashMap<Uuid, i32> = rust_batch.into_iter().map(|r| (r.id, r.attempt)).collect();
    assert_eq!(rust_ids.len(), 2);
    assert_eq!(rust_ids.get(&pending_legacy_id), Some(&1));
    assert_eq!(rust_ids.get(&expired_legacy_id), Some(&2));
    assert!(!rust_ids.contains_key(&active_legacy_id));
    assert!(!rust_ids.contains_key(&py_pending_id));
    assert!(!rust_ids.contains_key(&py_expired_id));

    // Expire the legacy active lease and ensure Rust re-claims it without touching Python rows.
    sqlx::query(
        "UPDATE workflow_dispatch_outbox SET leased_until = NOW() - INTERVAL '10 seconds' WHERE id = $1",
    )
    .bind(active_legacy_id)
    .execute(&pool)
    .await
    .unwrap();
    let rust_batch_2 = outbox
        .lease_batch(DispatchOrchestrator::Rust, RUST_TASK_QUEUE, 50, 60)
        .await
        .unwrap();
    assert_eq!(rust_batch_2.len(), 1);
    assert_eq!(rust_batch_2[0].id, active_legacy_id);
    assert_eq!(rust_batch_2[0].attempt, 2);

    outbox.acknowledge(active_legacy_id, 1).await.unwrap();
    let still_leased = outbox
        .find_by_task(DurableTaskKind::QueryExecution, active_legacy_task)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(still_leased.status, DispatchStatus::Leased);
    outbox.acknowledge(active_legacy_id, 2).await.unwrap();
    let acknowledged = outbox
        .find_by_task(DurableTaskKind::QueryExecution, active_legacy_task)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(acknowledged.status, DispatchStatus::Acknowledged);

    // Python polling claims only the two Python rows.
    let py_batch = outbox
        .lease_batch(DispatchOrchestrator::Python, PYTHON_TASK_QUEUE, 50, 60)
        .await
        .unwrap();
    let py_ids: HashMap<Uuid, i32> = py_batch.into_iter().map(|r| (r.id, r.attempt)).collect();
    assert_eq!(py_ids.len(), 2);
    assert_eq!(py_ids.get(&py_pending_id), Some(&1));
    assert_eq!(py_ids.get(&py_expired_id), Some(&2));
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "requires PostgreSQL with permission to create an isolated test database"]
async fn active_uniqueness_for_dbt_and_refresh_does_not_create_duplicate_outbox_rows(pool: PgPool) {
    let fx = seed_all(&pool, "unique-active").await;
    let router = Arc::new(SwitchableRouter::new(WorkflowRoute::rust()));
    let refresh_repo =
        PostgresWorkspaceLakeRefreshRepository::with_router(pool.clone(), router.clone());
    let dbt_repo = PostgresDbtMaterializationRepository::with_router(pool.clone(), router.clone());

    let refresh_1 = Uuid::new_v4();
    let created_refresh = refresh_repo
        .create_or_find_active(
            fx.workspace_id,
            refresh_1,
            &DurableTaskKind::WorkspaceLakeRefresh.format_workflow_id(refresh_1),
            &[Uuid::new_v4()],
            &LakeRefreshScope::FullWorkspace,
        )
        .await
        .unwrap();
    assert_eq!(created_refresh.id, refresh_1);

    let dbt_1 = Uuid::new_v4();
    let created_dbt = dbt_repo
        .create(
            dbt_1,
            fx.workspace_id,
            fx.dbt_project_id,
            fx.dbt_revision_id,
            fx.dbt_model_id,
            &DurableTaskKind::DbtMaterialization.format_workflow_id(dbt_1),
        )
        .await
        .unwrap();
    assert_eq!(created_dbt.id, dbt_1);

    router.set_route(WorkflowRoute::python_default());

    let refresh_2 = Uuid::new_v4();
    let returned_refresh = refresh_repo
        .create_or_find_active(
            fx.workspace_id,
            refresh_2,
            &DurableTaskKind::WorkspaceLakeRefresh.format_workflow_id(refresh_2),
            &[Uuid::new_v4()],
            &LakeRefreshScope::FullWorkspace,
        )
        .await
        .unwrap();
    assert_eq!(returned_refresh.id, refresh_1);
    assert!(outbox_rows(&pool, DurableTaskKind::WorkspaceLakeRefresh, refresh_2)
        .await
        .is_empty());
    let refresh_1_rows = outbox_rows(&pool, DurableTaskKind::WorkspaceLakeRefresh, refresh_1).await;
    assert_eq!(refresh_1_rows.len(), 1);
    assert_eq!(refresh_1_rows[0].orchestrator, DispatchOrchestrator::Rust);
    assert_eq!(refresh_1_rows[0].task_queue, RUST_TASK_QUEUE);

    let dbt_2 = Uuid::new_v4();
    let returned_dbt = dbt_repo
        .create(
            dbt_2,
            fx.workspace_id,
            fx.dbt_project_id,
            fx.dbt_revision_id,
            fx.dbt_model_id,
            &DurableTaskKind::DbtMaterialization.format_workflow_id(dbt_2),
        )
        .await
        .unwrap();
    assert_eq!(returned_dbt.id, dbt_1);
    assert!(outbox_rows(&pool, DurableTaskKind::DbtMaterialization, dbt_2)
        .await
        .is_empty());
    let dbt_1_rows = outbox_rows(&pool, DurableTaskKind::DbtMaterialization, dbt_1).await;
    assert_eq!(dbt_1_rows.len(), 1);
    assert_eq!(dbt_1_rows[0].orchestrator, DispatchOrchestrator::Rust);
    assert_eq!(dbt_1_rows[0].task_queue, RUST_TASK_QUEUE);
}
