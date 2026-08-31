use serde::{Deserialize, Serialize};

use crate::domain::data_schema::RelationSchema;

/// Type-safe, validated Lake table identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LakeTableName(String);

impl LakeTableName {
    pub fn new(raw: &str) -> Result<Self, String> {
        let name = normalized_table_name(raw)?;
        Ok(Self(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

impl std::fmt::Display for LakeTableName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedLakeTable {
    pub name: LakeTableName,
    pub schema: RelationSchema,
    pub source_relation: Option<String>,
}

impl ImportedLakeTable {
    pub fn new(
        name: LakeTableName,
        row_count: i64,
        columns: Vec<crate::domain::data_schema::RelationColumn>,
        source_relation: Option<String>,
    ) -> Result<Self, String> {
        let schema = RelationSchema::new(name.as_str(), row_count, columns)?;
        Ok(Self {
            name,
            schema,
            source_relation,
        })
    }

    pub fn row_count(&self) -> i64 {
        self.schema.row_count
    }

    pub fn schema_json(&self) -> serde_json::Value {
        self.schema.lake_schema_json()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DatasetTableMembership {
    pub dataset_name: String,
    pub table_name: LakeTableName,
}

impl DatasetTableMembership {
    pub fn new(dataset_name: impl Into<String>, table_name: LakeTableName) -> Result<Self, String> {
        let dataset_name = crate::domain::datasets::validate_name(&dataset_name.into())?;
        Ok(Self {
            dataset_name,
            table_name,
        })
    }
}

pub fn normalized_table_name(value: &str) -> Result<String, String> {
    quoted_table_name(value).map(|name| name.trim_matches('"').to_string())
}

pub fn quoted_table_name(value: &str) -> Result<String, String> {
    let cleaned = value.trim().replace(
        |character: char| !character.is_ascii_alphanumeric() && character != '_',
        "_",
    );
    (!cleaned.is_empty() && cleaned.len() <= 255)
        .then_some(format!("\"{}\"", cleaned.replace('"', "\"\"")))
        .ok_or_else(|| "Invalid lake table name".to_string())
}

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

    #[test]
    fn constructs_typed_imports_and_memberships() {
        let name = LakeTableName::new("orders").unwrap();
        let imported = ImportedLakeTable::new(
            name.clone(),
            4,
            vec![crate::domain::data_schema::RelationColumn::new("id", "BIGINT").unwrap()],
            Some("staging.orders".to_string()),
        )
        .unwrap();
        assert_eq!(imported.row_count(), 4);
        assert_eq!(
            imported.schema_json(),
            serde_json::json!([{"name":"id","type":"BIGINT"}])
        );

        let membership = DatasetTableMembership::new("sales", name).unwrap();
        assert_eq!(membership.dataset_name, "sales");
        assert!(DatasetTableMembership::new(" ", LakeTableName::new("orders").unwrap()).is_err());
    }
}
