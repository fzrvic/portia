use crate::schema::RelationSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublishedTable {
    pub id: Uuid,
    pub schema: RelationSchema,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Publication {
    pub workspace_id: Uuid,
    pub source_revision: i64,
    pub snapshot_id: i64,
    pub tables: Vec<PublishedTable>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogStatus {
    pub publication: Option<Publication>,
    pub pending: bool,
    pub error: Option<String>,
}
