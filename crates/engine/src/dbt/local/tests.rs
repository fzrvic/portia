use super::{
    model::RevisionModel,
    promotion::{LocalDbtPromotion, PromotionIdentity},
    repository::{LocalDbtRepository, SqliteDbtRepository},
};
use crate::{
    local_runtime::{cancellation::Cancellation, metadata::Metadata},
    sql_engine::local_dbt::DuckDbLocalPromotion,
    workspaces::{
        model::{LocalWorkspace, LocalWorkspaceState},
        repository::{LocalWorkspaceRepository, SqliteWorkspaceRepository},
    },
};
use uuid::Uuid;
struct Fixture {
    root: std::path::PathBuf,
    metadata: Metadata,
    repository: SqliteDbtRepository,
    workspace: Uuid,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
        std::fs::create_dir_all(&root).unwrap();
        let base = format!(
            "{}\n{}",
            crate::workspaces::repository::SCHEMA,
            crate::local_runtime::repository::SCHEMA
        );
        let metadata = Metadata::open_versioned(
            root.join("metadata.sqlite"),
            &[&base, super::repository::SCHEMA],
        )
        .unwrap();
        let workspace = Uuid::new_v4();
        SqliteWorkspaceRepository::new(metadata.clone())
            .insert(&LocalWorkspace {
                id: workspace,
                name: "Test".into(),
                state: LocalWorkspaceState::Ready,
                error: None,
                created_at: 0,
            })
            .unwrap();
        Self {
            repository: SqliteDbtRepository::new(metadata.clone()),
            metadata,
            root,
            workspace,
        }
    }
    fn identity(&self) -> PromotionIdentity {
        PromotionIdentity {
            task_id: Uuid::new_v4(),
            project_id: Uuid::new_v4(),
            revision_id: Uuid::new_v4(),
            model_id: Uuid::new_v4(),
            model_name: "orders".into(),
        }
    }
    fn staged(&self) -> std::path::PathBuf {
        let path = self.root.join("staged.duckdb");
        let c = duckdb::Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE SCHEMA dbt_output; CREATE TABLE dbt_output.orders AS SELECT 42 AS id;",
        )
        .unwrap();
        path
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}
#[test]
fn revisions_are_immutable_optimistic_and_workspace_scoped() {
    let f = Fixture::new();
    let project = f
        .repository
        .create_project(f.workspace, "Models", 0)
        .unwrap();
    let first = f
        .repository
        .save_model(
            f.workspace,
            project.id,
            None,
            RevisionModel::validate("orders", "select 1", vec![]).unwrap(),
            1,
        )
        .unwrap();
    let second = f
        .repository
        .save_model(
            f.workspace,
            project.id,
            Some(first.id),
            RevisionModel::validate("orders", "select 2", vec![]).unwrap(),
            2,
        )
        .unwrap();
    assert_eq!(first.models[0].id, second.models[0].id);
    assert_eq!(
        f.repository
            .revision(f.workspace, project.id, Some(first.id))
            .unwrap()
            .models[0]
            .sql,
        "select 1"
    );
    assert!(f
        .repository
        .save_model(
            f.workspace,
            project.id,
            Some(first.id),
            RevisionModel::validate("orders", "select 3", vec![]).unwrap(),
            3
        )
        .is_err());
    assert!(f
        .repository
        .revision(Uuid::new_v4(), project.id, Some(second.id))
        .is_err());
    assert!(f
        .repository
        .create_project(f.workspace, "models", 4)
        .is_err());
}
#[test]
fn promotion_is_idempotent_and_cannot_replace_imported_or_other_models() {
    let f = Fixture::new();
    let staged = f.staged();
    let active = f.root.join("active.duckdb");
    drop(duckdb::Connection::open(&active).unwrap());
    let promotion = DuckDbLocalPromotion;
    let identity = f.identity();
    let result = promotion
        .promote(&active, &staged, &identity, &Cancellation::default())
        .unwrap();
    assert_eq!(result["row_count"], 1);
    assert_eq!(
        promotion.receipt(&active, &identity).unwrap().unwrap(),
        result
    );
    assert_eq!(
        promotion
            .promote(&active, &staged, &identity, &Cancellation::default())
            .unwrap(),
        result
    );
    let other = f.identity();
    assert!(promotion
        .promote(&active, &staged, &other, &Cancellation::default())
        .unwrap_err()
        .contains("another model"));
    let source = f.root.join("source.duckdb");
    let c = duckdb::Connection::open(&source).unwrap();
    c.execute_batch("CREATE TABLE orders AS SELECT 7 id")
        .unwrap();
    drop(c);
    assert!(promotion
        .promote(&source, &staged, &identity, &Cancellation::default())
        .is_err());
    let c = duckdb::Connection::open(&source).unwrap();
    assert_eq!(
        c.query_row("SELECT id FROM orders", [], |r| r.get::<_, i32>(0))
            .unwrap(),
        7
    );
}
#[test]
fn receipt_failure_rolls_back_relation_replacement_and_ownership() {
    let f = Fixture::new();
    let staged = f.staged();
    let identity = f.identity();
    let active = f.root.join("active.duckdb");
    let c = duckdb::Connection::open(&active).unwrap();
    c.execute_batch("CREATE TABLE orders AS SELECT 7 id; CREATE SCHEMA _portia_local; CREATE TABLE _portia_local.dbt_owners(relation_name VARCHAR PRIMARY KEY,model_id VARCHAR UNIQUE,task_id VARCHAR NOT NULL,revision_id VARCHAR NOT NULL); CREATE TABLE _portia_local.dbt_promotions(task_id VARCHAR PRIMARY KEY,result VARCHAR CHECK(result='reject'),promoted_at BIGINT);").unwrap();
    c.execute(
        "INSERT INTO _portia_local.dbt_owners VALUES('orders',?,'previous','previous')",
        [identity.model_id.to_string()],
    )
    .unwrap();
    drop(c);
    assert!(DuckDbLocalPromotion
        .promote(&active, &staged, &identity, &Cancellation::default())
        .is_err());
    let c = duckdb::Connection::open(&active).unwrap();
    assert_eq!(
        c.query_row("SELECT id FROM orders", [], |r| r.get::<_, i32>(0))
            .unwrap(),
        7
    );
    assert_eq!(
        c.query_row(
            "SELECT count(*) FROM _portia_local.dbt_promotions",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}
#[test]
fn cancellation_prevents_promotion() {
    let f = Fixture::new();
    let staged = f.staged();
    let active = f.root.join("active.duckdb");
    drop(duckdb::Connection::open(&active).unwrap());
    let signal = Cancellation::default();
    signal.cancel();
    assert!(DuckDbLocalPromotion
        .promote(&active, &staged, &f.identity(), &signal)
        .unwrap_err()
        .contains("cancelled"));
}
#[test]
fn migration_upgrades_preserve_data_and_failed_upgrade_is_atomic() {
    let f = Fixture::new();
    let path = f.root.join("upgrade.sqlite");
    let old = Metadata::open_versioned(
        path.clone(),
        &["CREATE TABLE original(id INTEGER); INSERT INTO original VALUES(7);"],
    )
    .unwrap();
    assert!(Metadata::open_versioned(
        path.clone(),
        &["", "CREATE TABLE broken(id INTEGER); INVALID SQL;"]
    )
    .is_err());
    assert_eq!(
        old.connect()
            .unwrap()
            .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    let upgraded = Metadata::open_versioned(path, &["", "CREATE TABLE next(id INTEGER);"]).unwrap();
    assert_eq!(
        upgraded
            .connect()
            .unwrap()
            .query_row("SELECT id FROM original", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        7
    );
    assert_eq!(
        f.metadata
            .connect()
            .unwrap()
            .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[test]
fn artifact_reads_are_bounded_and_reject_symlinks() {
    use super::artifacts::{ArtifactKind, LocalDbtArtifacts};
    use crate::workspaces::provisioning::{WorkspaceFiles, WorkspaceProvisioner};
    let f = Fixture::new();
    let files = std::sync::Arc::new(WorkspaceFiles::new(&f.root.join("workspaces")).unwrap());
    files.provision(f.workspace).unwrap();
    let artifacts = LocalDbtArtifacts::new(files);
    let task = Uuid::new_v4();
    let directory = artifacts.create(f.workspace, task).unwrap();
    std::fs::write(directory.join("runtime.log"), vec![b'x'; 256 * 1024 + 10]).unwrap();
    let read = artifacts
        .read(f.workspace, task, ArtifactKind::RuntimeLog)
        .unwrap();
    assert!(read.truncated);
    assert_eq!(read.content.len(), 256 * 1024);
    #[cfg(unix)]
    {
        std::fs::remove_file(directory.join("runtime.log")).unwrap();
        let outside = f.root.join("outside.log");
        std::fs::write(&outside, "private").unwrap();
        std::os::unix::fs::symlink(outside, directory.join("runtime.log")).unwrap();
        assert!(artifacts
            .read(f.workspace, task, ArtifactKind::RuntimeLog)
            .is_err());
    }
}

#[test]
fn local_test_values_cannot_introduce_jinja_evaluation() {
    let tests = vec![crate::dbt::model::DbtTestDefinition {
        kind: "accepted_values".into(),
        column: "status".into(),
        values: Some(vec!["{{ modules.os.getcwd() }}".into()]),
    }];
    assert!(
        RevisionModel::validate("orders", "SELECT 'open' status", tests)
            .unwrap_err()
            .contains("template delimiters")
    );
}
