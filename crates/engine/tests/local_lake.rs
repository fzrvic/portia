//! Requires the pinned native extension bundle; run explicitly in native CI.
use portia_engine::{
    datasets::local::{
        materialization::LocalEnvironmentMaterializer,
        model::{LocalDataset, LocalEnvironment},
    },
    lake::local::publication::LocalCatalogPublisher,
    local_runtime::cancellation::Cancellation,
    sql_engine::{
        extensions::BundledExtensions, local_changes, local_lake::DuckLakePublisher,
        local_materialization::DuckDbEnvironmentMaterializer,
    },
    workspaces::provisioning::{WorkspaceFiles, WorkspaceProvisioner},
};
use std::sync::Arc;
use uuid::Uuid;
#[test]
#[ignore = "requires PORTIA_TEST_DUCKLAKE with the pinned native extension bundle"]
fn failed_environment_receipt_rolls_back_data_and_retry_applies_once() {
    let extensions =
        std::env::var_os("PORTIA_TEST_DUCKLAKE").expect("Set native extension directory");
    let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
    let files = Arc::new(WorkspaceFiles::new(&root).unwrap());
    let ws = Uuid::new_v4();
    files.provision(ws).unwrap();
    {
        let c = duckdb::Connection::open(files.database(ws).unwrap()).unwrap();
        c.execute_batch("BEGIN; CREATE TABLE items AS SELECT 1 id")
            .unwrap();
        local_changes::append(&c, Uuid::new_v4(), "items", "test", &serde_json::json!({})).unwrap();
        c.execute_batch("COMMIT").unwrap();
    }
    let publisher = Arc::new(DuckLakePublisher::new(
        files.clone(),
        BundledExtensions::new(std::path::Path::new(&extensions)).unwrap(),
    ));
    let p = publisher.publish(ws, &Cancellation::default()).unwrap();
    let dataset = LocalDataset {
        id: Uuid::new_v4(),
        workspace_id: ws,
        name: "analytics".into(),
        revision: 1,
        table_ids: vec![p.tables[0].id],
    };
    let env = LocalEnvironment {
        id: Uuid::new_v4(),
        workspace_id: ws,
        name: "Analyst".into(),
        revision: 1,
        dataset_ids: vec![dataset.id],
        state: "PENDING".into(),
        applied_source_revision: None,
        applied_snapshot_id: None,
        error: None,
    };
    let materializer = DuckDbEnvironmentMaterializer::new(files.clone(), publisher.clone());
    materializer
        .apply(&p, &env, &[dataset.clone()], &Cancellation::default())
        .unwrap();
    let path = files.environment_database(ws, env.id, false).unwrap();
    let old_receipt: String = {
        let c = duckdb::Connection::open(&path).unwrap();
        c.query_row(
            "SELECT receipt FROM _portia_local.environment_applied",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    // An injected persistence failure occurs after replacing the data, before COMMIT.
    {
        let c = duckdb::Connection::open(&path).unwrap();
        c.execute_batch(&format!("DROP TABLE _portia_local.environment_applied; CREATE TABLE _portia_local.environment_applied(receipt VARCHAR CHECK(receipt='{}'));",old_receipt.replace('\'',"''"))).unwrap();
        c.execute(
            "INSERT INTO _portia_local.environment_applied VALUES(?1)",
            [&old_receipt],
        )
        .unwrap();
    }
    {
        let c = duckdb::Connection::open(files.database(ws).unwrap()).unwrap();
        c.execute_batch("BEGIN; UPDATE items SET id=2").unwrap();
        local_changes::append(&c, Uuid::new_v4(), "items", "test", &serde_json::json!({})).unwrap();
        c.execute_batch("COMMIT").unwrap();
    }
    let next = publisher.publish(ws, &Cancellation::default()).unwrap();
    assert_eq!(p.tables[0].id, next.tables[0].id);
    assert!(materializer
        .apply(&next, &env, &[dataset.clone()], &Cancellation::default())
        .is_err());
    {
        let c = duckdb::Connection::open(&path).unwrap();
        assert_eq!(
            c.query_row("SELECT id FROM analytics.items", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            c.query_row(
                "SELECT receipt FROM _portia_local.environment_applied",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            old_receipt
        );
        c.execute_batch("DROP TABLE _portia_local.environment_applied; CREATE TABLE _portia_local.environment_applied(receipt VARCHAR)").unwrap();
        c.execute(
            "INSERT INTO _portia_local.environment_applied VALUES(?1)",
            [&old_receipt],
        )
        .unwrap();
    }
    materializer
        .apply(&next, &env, &[dataset.clone()], &Cancellation::default())
        .unwrap();
    materializer
        .apply(&next, &env, &[dataset], &Cancellation::default())
        .unwrap();
    {
        let c = duckdb::Connection::open(&path).unwrap();
        assert_eq!(
            c.query_row("SELECT id FROM analytics.items", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}
