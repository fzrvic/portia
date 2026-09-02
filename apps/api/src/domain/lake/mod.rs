//! Lake bounded context domain models, entities, and validation invariants.

pub mod change_event;
pub mod name;
pub mod origin;
pub mod status;
pub mod table;

pub use change_event::{LakeChangeEvent, LakeChangeType};
pub use name::{normalized_table_name, quoted_table_name, DatasetTableMembership, LakeTableName};
pub use origin::{LakeProducer, LakeProducerType};
pub use status::LakeTableStatus;
pub use table::{ImportedLakeTable, LakeTable};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_lake_table_names() {
        assert_eq!(
            normalized_table_name(" Orders-2026 ").unwrap(),
            "Orders_2026"
        );
        assert!(normalized_table_name(" ").is_err());

        let table_name = LakeTableName::new(" user-events ").unwrap();
        assert_eq!(table_name.as_str(), "user_events");
        assert_eq!(table_name.to_string(), "user_events");
    }
}
