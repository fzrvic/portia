//! Lake domain models (re-export).

pub use crate::modules::lake::model::{
    normalized_table_name, quoted_table_name, DatasetTableMembership, ImportedLakeTable,
    LakeChangeEvent, LakeChangeType, LakeProducer, LakeProducerType, LakeTable, LakeTableName,
    LakeTableStatus,
};
