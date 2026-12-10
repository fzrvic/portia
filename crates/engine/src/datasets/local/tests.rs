use super::{
    model::*,
    repository::{LocalDatasetRepository, SqliteDatasetRepository},
    service::LocalDatasetService,
};
use crate::{
    lake::local::{
        model::{Publication, PublishedTable},
        repository::{CatalogRepository, SqliteCatalogRepository},
    },
    local_runtime::{
        cancellation::Cancellation,
        metadata::Metadata,
        repository::{SqliteTaskRepository, TaskRepository},
    },
    schema::RelationSchema,
};
use std::sync::Arc;
use uuid::Uuid;
struct Fixture {
    root: std::path::PathBuf,
    ws: Uuid,
    table: Uuid,
    repo: Arc<dyn LocalDatasetRepository>,
    service: LocalDatasetService,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
        std::fs::create_dir(&root).unwrap();
        let base = format!(
            "{}\n{}",
            crate::workspaces::repository::SCHEMA,
            crate::local_runtime::repository::SCHEMA
        );
        let m = Metadata::open_versioned(
            root.join("meta.sqlite"),
            &[
                &base,
                crate::lake::local::repository::SCHEMA,
                super::repository::SCHEMA,
            ],
        )
        .unwrap();
        let ws = Uuid::new_v4();
        m.connect()
            .unwrap()
            .execute(
                "INSERT INTO local_workspaces(id,name,state,created_at) VALUES(?1,'One','READY',0)",
                [ws.to_string()],
            )
            .unwrap();
        let catalog: Arc<dyn CatalogRepository> = Arc::new(SqliteCatalogRepository::new(m.clone()));
        let table = Uuid::new_v4();
        catalog
            .save(&Publication {
                workspace_id: ws,
                source_revision: 1,
                snapshot_id: 1,
                tables: vec![PublishedTable {
                    id: table,
                    schema: RelationSchema::new("items", 1, vec![]).unwrap(),
                }],
            })
            .unwrap();
        let repo: Arc<dyn LocalDatasetRepository> =
            Arc::new(SqliteDatasetRepository::new(m.clone()));
        let tasks: Arc<dyn TaskRepository> = Arc::new(SqliteTaskRepository::new(m));
        let service = LocalDatasetService::new(repo.clone(), catalog, tasks);
        Self {
            root,
            ws,
            table,
            repo,
            service,
        }
    }
    fn apply(&self, change: DatasetMutation) -> serde_json::Value {
        let task = self.service.enqueue(self.ws, change.clone()).unwrap();
        self.service
            .apply(self.ws, task.id, &change, &Cancellation::default())
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}
#[test]
fn rejects_cross_workspace_membership_conflicts_and_attached_deletion() {
    let f = Fixture::new();
    let id = Uuid::new_v4();
    assert!(f
        .service
        .enqueue(
            f.ws,
            DatasetMutation::CreateDataset {
                id,
                name: "sales".into(),
                table_ids: vec![Uuid::new_v4()]
            }
        )
        .is_err());
    f.apply(DatasetMutation::CreateDataset {
        id,
        name: "sales".into(),
        table_ids: vec![f.table],
    });
    let env = Uuid::new_v4();
    f.apply(DatasetMutation::CreateEnvironment {
        id: env,
        name: "Analysis".into(),
        dataset_ids: vec![id],
    });
    assert!(f
        .service
        .enqueue(
            f.ws,
            DatasetMutation::DeleteDataset {
                id,
                expected_revision: 1
            }
        )
        .is_err());
    let change = DatasetMutation::UpdateDataset {
        id,
        expected_revision: 1,
        table_ids: vec![],
    };
    let task = f.service.enqueue(f.ws, change.clone()).unwrap();
    f.service
        .apply(f.ws, task.id, &change, &Cancellation::default())
        .unwrap();
    let stale = f.service.enqueue(f.ws, change.clone()).unwrap();
    assert!(f
        .service
        .apply(f.ws, stale.id, &change, &Cancellation::default())
        .is_err());
    assert_eq!(f.repo.datasets(f.ws).unwrap()[0].revision, 2);
    assert_eq!(f.repo.environments(f.ws).unwrap()[0].state, "PENDING");
}
#[test]
fn committed_metadata_replays_once_but_cancel_before_commit_has_no_effect() {
    let f = Fixture::new();
    let change = DatasetMutation::CreateDataset {
        id: Uuid::new_v4(),
        name: "sales".into(),
        table_ids: vec![f.table],
    };
    let task = f.service.enqueue(f.ws, change.clone()).unwrap();
    let cancelled = Cancellation::default();
    cancelled.cancel();
    assert!(f.service.apply(f.ws, task.id, &change, &cancelled).is_err());
    assert!(f.repo.datasets(f.ws).unwrap().is_empty());
    let receipt = f
        .service
        .apply(f.ws, task.id, &change, &Cancellation::default())
        .unwrap();
    assert_eq!(
        f.service.apply(f.ws, task.id, &change, &cancelled).unwrap(),
        receipt
    );
    assert_eq!(f.repo.datasets(f.ws).unwrap().len(), 1);
}
