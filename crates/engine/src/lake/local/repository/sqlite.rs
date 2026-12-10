use super::CatalogRepository;
use crate::{
    lake::local::model::{CatalogStatus, Publication},
    local_runtime::metadata::Metadata,
};
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;
pub struct SqliteCatalogRepository {
    metadata: Metadata,
}
impl SqliteCatalogRepository {
    pub fn new(metadata: Metadata) -> Self {
        Self { metadata }
    }
}
impl CatalogRepository for SqliteCatalogRepository {
    fn get(&self, workspace: Uuid) -> Result<CatalogStatus, String> {
        let row: Option<(Option<String>, bool, Option<String>)> = self
            .metadata
            .connect()?
            .query_row(
                "SELECT publication,pending,error FROM local_catalogs WHERE workspace_id=?1",
                [workspace.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match row {
            None => Ok(CatalogStatus {
                publication: None,
                pending: true,
                error: None,
            }),
            Some((publication, pending, error)) => Ok(CatalogStatus {
                publication: publication
                    .map(|s| serde_json::from_str(&s))
                    .transpose()
                    .map_err(|e| e.to_string())?,
                pending,
                error,
            }),
        }
    }
    fn pending(&self, workspace: Uuid, error: Option<&str>) -> Result<(), String> {
        self.metadata.connect()?.execute("INSERT INTO local_catalogs(workspace_id,pending,error) VALUES(?1,1,?2) ON CONFLICT(workspace_id) DO UPDATE SET pending=1,error=excluded.error",params![workspace.to_string(),error]).map_err(|e|e.to_string())?;
        Ok(())
    }
    fn save(&self, p: &Publication) -> Result<(), String> {
        self.metadata.connect()?.execute("INSERT INTO local_catalogs(workspace_id,publication,pending,error) VALUES(?1,?2,0,NULL) ON CONFLICT(workspace_id) DO UPDATE SET publication=excluded.publication,pending=0,error=NULL",params![p.workspace_id.to_string(),serde_json::to_string(p).map_err(|e|e.to_string())?]).map_err(|e|e.to_string())?;
        Ok(())
    }
}
