//! Datasets bounded context domain models, entities, and operations.

pub mod dataset;
pub mod name;
pub mod operation;

pub use dataset::Dataset;
pub use name::DatasetName;
pub use operation::{DatasetOperation, DatasetOperationKind};

/// Validates a dataset name string (for backward compatibility).
pub fn validate_name(name: &str) -> Result<String, String> {
    DatasetName::new(name).map(|n| n.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_dataset_name_inputs() {
        assert!(validate_name("").is_err());
        assert!(validate_name(&"a".repeat(256)).is_err());
        assert_eq!(
            validate_name(" marketing_campaign ").unwrap(),
            "marketing_campaign"
        );
    }
}
