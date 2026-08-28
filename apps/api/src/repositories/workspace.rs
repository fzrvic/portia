//! Compatibility re-exports for workspaces during DDD migration.

pub use crate::application::ports::workspace::{
    QueryEngineRecord, StorageRecord, UserRecord, WorkspaceDetailsRecord, WorkspaceFilesRecord,
    WorkspaceRecord, WorkspaceRepository,
};
pub use crate::infrastructure::postgres::workspace::PostgresWorkspaceRepository;

pub type User = UserRecord;
pub type Workspace = WorkspaceRecord;
pub type QueryEngine = QueryEngineRecord;
pub type Storage = StorageRecord;
pub type WorkspaceDetails = WorkspaceDetailsRecord;
pub type WorkspaceFiles = WorkspaceFilesRecord;
