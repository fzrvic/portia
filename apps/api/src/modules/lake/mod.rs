pub mod catalog;
pub mod duckdb_catalog;
pub mod model;
pub mod repository;
pub mod save_query_result;
pub mod service;
pub mod workflow;

pub use model::{
    normalized_table_name, quoted_table_name, DatasetTableMembership, ImportedLakeTable,
    LakeChangeEvent, LakeChangeType, LakeImportJob, LakeProducer, LakeProducerType, LakeTable,
    LakeTableName, LakeTableStatus,
};

pub use repository::{
    LakeJobRepository, LakeRepository, PostgresLakeJobRepository, PostgresLakeRepository,
};

pub use save_query_result::SaveQueryResultToLake;

pub use service::LakeApplicationService;

pub use workflow::LakeWorkflowLauncher;

pub use catalog::LakePromotionReceipt;

pub use catalog::LakeCatalogManager;

#[cfg(test)]
pub use catalog::MockLakeCatalogManager;

pub use duckdb_catalog::DuckDbLakeCatalogEngine;

pub mod ingestion;
