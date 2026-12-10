use super::LocalDbtRepository;
use crate::{
    dbt::local::model::{LocalProject, LocalRevision, RevisionModel},
    local_runtime::metadata::Metadata,
};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;
#[derive(Clone)]
pub struct SqliteDbtRepository {
    metadata: Metadata,
}
impl SqliteDbtRepository {
    pub fn new(metadata: Metadata) -> Self {
        Self { metadata }
    }
}
fn project(connection: &Connection, workspace: Uuid, id: Uuid) -> Result<LocalProject, String> {
    let row=connection.query_row("SELECT name,latest_revision_id,created_at FROM local_dbt_projects WHERE workspace_id=?1 AND id=?2",params![workspace.to_string(),id.to_string()],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<String>>(1)?,r.get::<_,i64>(2)?))).optional().map_err(|e|e.to_string())?.ok_or("dbt project not found in this workspace")?;
    Ok(LocalProject {
        id,
        workspace_id: workspace,
        name: row.0,
        latest_revision_id: row
            .1
            .map(|s| Uuid::parse_str(&s))
            .transpose()
            .map_err(|e| e.to_string())?,
        created_at: row.2,
    })
}
fn revision(
    connection: &Connection,
    workspace: Uuid,
    id: Uuid,
    requested: Option<Uuid>,
) -> Result<LocalRevision, String> {
    let project = project(connection, workspace, id)?;
    let revision = requested
        .or(project.latest_revision_id)
        .ok_or("dbt project has no saved revision")?;
    let row = connection
        .query_row(
            "SELECT models,created_at FROM local_dbt_revisions WHERE project_id=?1 AND id=?2",
            params![id.to_string(), revision.to_string()],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("dbt revision not found in this project")?;
    Ok(LocalRevision {
        id: revision,
        project_id: id,
        models: serde_json::from_str(&row.0).map_err(|e| e.to_string())?,
        created_at: row.1,
    })
}
impl LocalDbtRepository for SqliteDbtRepository {
    fn create_project(
        &self,
        workspace: Uuid,
        name: &str,
        now: i64,
    ) -> Result<LocalProject, String> {
        let id = Uuid::new_v4();
        self.metadata.connect()?.execute("INSERT INTO local_dbt_projects(id,workspace_id,name,created_at) SELECT ?1,?2,?3,?4 WHERE EXISTS(SELECT 1 FROM local_workspaces WHERE id=?2 AND state='READY')",params![id.to_string(),workspace.to_string(),name,now]).map_err(|e|e.to_string())?;
        project(&self.metadata.connect()?, workspace, id)
    }
    fn list_projects(&self, workspace: Uuid) -> Result<Vec<LocalProject>, String> {
        let c = self.metadata.connect()?;
        let mut statement = c
            .prepare(
                "SELECT id FROM local_dbt_projects WHERE workspace_id=?1 ORDER BY created_at,id",
            )
            .map_err(|e| e.to_string())?;
        let ids = statement
            .query_map([workspace.to_string()], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        ids.into_iter()
            .map(|id| {
                project(
                    &c,
                    workspace,
                    Uuid::parse_str(&id).map_err(|e| e.to_string())?,
                )
            })
            .collect()
    }
    fn revision(
        &self,
        workspace: Uuid,
        project: Uuid,
        requested: Option<Uuid>,
    ) -> Result<LocalRevision, String> {
        revision(&self.metadata.connect()?, workspace, project, requested)
    }
    fn save_model(
        &self,
        workspace: Uuid,
        id: Uuid,
        expected_revision: Option<Uuid>,
        mut model: RevisionModel,
        now: i64,
    ) -> Result<LocalRevision, String> {
        let mut c = self.metadata.connect()?;
        let tx = c
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        let project = project(&tx, workspace, id)?;
        if project.latest_revision_id != expected_revision {
            return Err("Project revision changed; reload before saving".into());
        }
        let mut models = if project.latest_revision_id.is_some() {
            revision(&tx, workspace, id, None)?.models
        } else {
            vec![]
        };
        if let Some(existing) = models
            .iter_mut()
            .find(|item| item.name.eq_ignore_ascii_case(&model.name))
        {
            if existing.name != model.name {
                return Err("Model names must retain their original case".into());
            }
            model.id = existing.id;
            *existing = model;
        } else {
            models.push(model);
        }
        if models.len() > 100 {
            return Err("Local dbt projects support at most 100 models".into());
        }
        let serialized = serde_json::to_string(&models).map_err(|e| e.to_string())?;
        if serialized.len() > 4 * 1024 * 1024 {
            return Err("Local dbt project revision exceeds 4 MiB".into());
        }
        let result = LocalRevision {
            id: Uuid::new_v4(),
            project_id: id,
            models,
            created_at: now,
        };
        tx.execute(
            "INSERT INTO local_dbt_revisions(id,project_id,models,created_at) VALUES(?1,?2,?3,?4)",
            params![result.id.to_string(), id.to_string(), serialized, now],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE local_dbt_projects SET latest_revision_id=?2 WHERE id=?1",
            params![id.to_string(), result.id.to_string()],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(result)
    }
}
