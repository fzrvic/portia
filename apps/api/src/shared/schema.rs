//! Provider-neutral relation schema shared across SQL engines and feature modules.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationColumn {
    pub name: String,
    pub data_type: String,
    #[serde(default, skip_serializing)]
    pub primary_key: bool,
}

impl RelationColumn {
    pub fn new(name: impl Into<String>, data_type: impl Into<String>) -> Result<Self, String> {
        let name = name.into();
        let data_type = data_type.into();
        if name.trim().is_empty() {
            return Err("Column name cannot be empty".to_string());
        }
        if data_type.trim().is_empty() {
            return Err("Column data type cannot be empty".to_string());
        }
        Ok(Self {
            name,
            data_type,
            primary_key: false,
        })
    }

    pub fn primary_key(mut self, primary_key: bool) -> Self {
        self.primary_key = primary_key;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationSchema {
    pub name: String,
    #[serde(default)]
    pub row_count: i64,
    pub columns: Vec<RelationColumn>,
}

impl RelationSchema {
    pub fn new(
        name: impl Into<String>,
        row_count: i64,
        columns: Vec<RelationColumn>,
    ) -> Result<Self, String> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err("Relation name cannot be empty".to_string());
        }
        if row_count < 0 {
            return Err("Relation row count cannot be negative".to_string());
        }
        Ok(Self {
            name,
            row_count,
            columns,
        })
    }

    /// Construct a RelationSchema by parsing Lake schema JSON array ([{"name": "...", "type": "..."}]).
    pub fn from_lake_schema(
        name: impl Into<String>,
        row_count: i64,
        value: &serde_json::Value,
    ) -> Result<Self, String> {
        let columns = match value {
            serde_json::Value::Array(arr) => {
                let mut cols = Vec::with_capacity(arr.len());
                for item in arr {
                    let col_name = item
                        .get("name")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| "Column name missing in schema JSON".to_string())?;
                    let col_type = item
                        .get("type")
                        .or_else(|| item.get("data_type"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("TEXT");
                    cols.push(RelationColumn::new(col_name, col_type)?);
                }
                cols
            }
            _ => Vec::new(),
        };

        Self::new(name, row_count, columns)
    }

    /// Preserve the Lake repository's historical JSON array shape.
    pub fn lake_schema_json(&self) -> serde_json::Value {
        serde_json::Value::Array(
            self.columns
                .iter()
                .map(|column| {
                    serde_json::json!({
                        "name": column.name,
                        "type": column.data_type,
                    })
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_schema_and_preserves_lake_json_shape() {
        let schema = RelationSchema::new(
            "orders",
            2,
            vec![RelationColumn::new("id", "BIGINT")
                .unwrap()
                .primary_key(true)],
        )
        .unwrap();
        assert_eq!(
            schema.lake_schema_json(),
            serde_json::json!([{"name": "id", "type": "BIGINT"}])
        );
        assert_eq!(
            serde_json::to_value(&schema.columns[0]).unwrap(),
            serde_json::json!({"name": "id", "data_type": "BIGINT"})
        );
        assert!(RelationSchema::new("", 0, vec![]).is_err());
        assert!(RelationSchema::new("orders", -1, vec![]).is_err());
        assert!(RelationColumn::new("", "TEXT").is_err());
    }
}
