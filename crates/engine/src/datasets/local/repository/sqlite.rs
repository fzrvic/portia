use super::LocalDatasetRepository;
use crate::{
    datasets::local::model::{DatasetMutation, LocalDataset, LocalEnvironment},
    local_runtime::metadata::Metadata,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;
pub struct SqliteDatasetRepository {
    metadata: Metadata,
}
impl SqliteDatasetRepository {
    pub fn new(metadata: Metadata) -> Self {
        Self { metadata }
    }
}
fn receipt(c: &Connection, workspace: Uuid, task: Uuid) -> Result<Option<Value>, String> {
    let raw: Option<String> = c
        .query_row(
            "SELECT result FROM local_dataset_receipts WHERE workspace_id=?1 AND task_id=?2",
            params![workspace.to_string(), task.to_string()],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    raw.map(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
        .transpose()
}
fn affected(n: usize) -> Result<(), String> {
    if n != 1 {
        Err("Item is missing or its revision changed; reload before saving".into())
    } else {
        Ok(())
    }
}
fn encoded(ids: &[Uuid]) -> Result<String, String> {
    serde_json::to_string(ids).map_err(|e| e.to_string())
}
impl LocalDatasetRepository for SqliteDatasetRepository {
    fn datasets(&self, workspace: Uuid) -> Result<Vec<LocalDataset>, String> {
        let c = self.metadata.connect()?;
        let mut s=c.prepare("SELECT id,name,revision,table_ids FROM local_datasets WHERE workspace_id=?1 ORDER BY name,id").map_err(|e|e.to_string())?;
        let rows = s
            .query_map([workspace.to_string()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        rows.into_iter()
            .map(|(id, name, revision, ids)| {
                Ok(LocalDataset {
                    id: Uuid::parse_str(&id).map_err(|e| e.to_string())?,
                    workspace_id: workspace,
                    name,
                    revision,
                    table_ids: serde_json::from_str(&ids).map_err(|e| e.to_string())?,
                })
            })
            .collect()
    }
    fn environments(&self, workspace: Uuid) -> Result<Vec<LocalEnvironment>, String> {
        let c = self.metadata.connect()?;
        let mut s=c.prepare("SELECT id,name,revision,dataset_ids,state,applied_source_revision,applied_snapshot_id,error FROM local_query_environments WHERE workspace_id=?1 ORDER BY name,id").map_err(|e|e.to_string())?;
        let rows = s
            .query_map([workspace.to_string()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                    r.get::<_, Option<String>>(7)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        rows.into_iter()
            .map(
                |(
                    id,
                    name,
                    revision,
                    ids,
                    state,
                    applied_source_revision,
                    applied_snapshot_id,
                    error,
                )| {
                    Ok(LocalEnvironment {
                        id: Uuid::parse_str(&id).map_err(|e| e.to_string())?,
                        workspace_id: workspace,
                        name,
                        revision,
                        dataset_ids: serde_json::from_str(&ids).map_err(|e| e.to_string())?,
                        state,
                        applied_source_revision,
                        applied_snapshot_id,
                        error,
                    })
                },
            )
            .collect()
    }
    fn receipt(&self, workspace: Uuid, task: Uuid) -> Result<Option<Value>, String> {
        receipt(&self.metadata.connect()?, workspace, task)
    }
    fn commit(
        &self,
        workspace: Uuid,
        task: Uuid,
        change: &DatasetMutation,
    ) -> Result<Value, String> {
        let mut c = self.metadata.connect()?;
        let tx = c
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        if let Some(result) = receipt(&tx, workspace, task)? {
            return Ok(result);
        }
        let ws = workspace.to_string();
        let result = match change {
            DatasetMutation::CreateDataset {
                id,
                name,
                table_ids,
            } => {
                tx.execute(
                    "INSERT INTO local_datasets VALUES(?1,?2,?3,1,?4)",
                    params![id.to_string(), ws, name, encoded(table_ids)?],
                )
                .map_err(|e| e.to_string())?;
                json!({"dataset_id":id,"revision":1})
            }
            DatasetMutation::UpdateDataset {
                id,
                expected_revision,
                table_ids,
            } => {
                affected(tx.execute("UPDATE local_datasets SET table_ids=?4,revision=revision+1 WHERE workspace_id=?1 AND id=?2 AND revision=?3",params![ws,id.to_string(),expected_revision,encoded(table_ids)?]).map_err(|e|e.to_string())?)?;
                json!({"dataset_id":id,"revision":expected_revision+1})
            }
            DatasetMutation::DeleteDataset {
                id,
                expected_revision,
            } => {
                affected(tx.execute("DELETE FROM local_datasets WHERE workspace_id=?1 AND id=?2 AND revision=?3",params![ws,id.to_string(),expected_revision]).map_err(|e|e.to_string())?)?;
                json!({"deleted_dataset_id":id})
            }
            DatasetMutation::CreateEnvironment {
                id,
                name,
                dataset_ids,
            } => {
                tx.execute("INSERT INTO local_query_environments(id,workspace_id,name,revision,dataset_ids,state) VALUES(?1,?2,?3,1,?4,'PENDING')",params![id.to_string(),ws,name,encoded(dataset_ids)?]).map_err(|e|e.to_string())?;
                json!({"environment_id":id,"revision":1})
            }
            DatasetMutation::UpdateEnvironment {
                id,
                expected_revision,
                dataset_ids,
            } => {
                affected(tx.execute("UPDATE local_query_environments SET dataset_ids=?4,revision=revision+1,state='PENDING',error=NULL WHERE workspace_id=?1 AND id=?2 AND revision=?3",params![ws,id.to_string(),expected_revision,encoded(dataset_ids)?]).map_err(|e|e.to_string())?)?;
                json!({"environment_id":id,"revision":expected_revision+1})
            }
        };
        // Pending state is conservative: no environment can serve an old dataset spec.
        tx.execute(
            "UPDATE local_query_environments SET state='PENDING',error=NULL WHERE workspace_id=?1",
            [&ws],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO local_dataset_receipts VALUES(?1,?2,?3)",
            params![task.to_string(), ws, result.to_string()],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(result)
    }
    fn environment_applied(
        &self,
        workspace: Uuid,
        id: Uuid,
        revision: i64,
        source: i64,
        snapshot: i64,
    ) -> Result<(), String> {
        affected(self.metadata.connect()?.execute("UPDATE local_query_environments SET state='READY',applied_source_revision=?4,applied_snapshot_id=?5,error=NULL WHERE workspace_id=?1 AND id=?2 AND revision=?3",params![workspace.to_string(),id.to_string(),revision,source,snapshot]).map_err(|e|e.to_string())?)
    }
    fn environment_failed(&self, workspace: Uuid, id: Uuid, error: &str) -> Result<(), String> {
        affected(self.metadata.connect()?.execute("UPDATE local_query_environments SET state='FAILED',error=?3 WHERE workspace_id=?1 AND id=?2",params![workspace.to_string(),id.to_string(),error]).map_err(|e|e.to_string())?)
    }
}
