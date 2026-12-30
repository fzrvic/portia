//! Strongly typed domain task commands for asynchronous workflows.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Command to execute a read-only SQL query on a workspace database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryExecutionCommand {
    pub execution_id: Uuid,
    pub workspace_id: Uuid,
    pub environment_provider: String,
    pub environment_db_path: String,
    pub sql_text: String,
    pub purpose: String,
}

impl QueryExecutionCommand {
    pub fn new(
        execution_id: Uuid,
        workspace_id: Uuid,
        environment_provider: impl Into<String>,
        environment_db_path: impl Into<String>,
        sql_text: impl Into<String>,
        purpose: impl Into<String>,
    ) -> Result<Self, String> {
        let environment_provider = environment_provider.into();
        let environment_db_path = environment_db_path.into();
        let sql_text = sql_text.into();
        let purpose = purpose.into();

        if execution_id.is_nil() {
            return Err("Execution ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        if environment_provider.trim().is_empty() {
            return Err("Environment provider cannot be empty".to_string());
        }
        if environment_db_path.trim().is_empty() {
            return Err("Environment database path cannot be empty".to_string());
        }
        if sql_text.trim().is_empty() {
            return Err("SQL text cannot be empty".to_string());
        }
        if purpose.trim().is_empty() {
            return Err("Purpose cannot be empty".to_string());
        }
        Ok(Self {
            execution_id,
            workspace_id,
            environment_provider,
            environment_db_path,
            sql_text,
            purpose,
        })
    }
}

/// Command to reconcile dataset Lake tables into environments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetReconciliationCommand {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub dataset_id: Uuid,
    pub operation: String,
    pub requested_name: Option<String>,
    pub requested_description: Option<String>,
    pub requested_table_ids: Vec<Uuid>,
}

impl DatasetReconciliationCommand {
    pub fn new(
        job_id: Uuid,
        workspace_id: Uuid,
        dataset_id: Uuid,
        operation: impl Into<String>,
        requested_name: Option<String>,
        requested_description: Option<String>,
        requested_table_ids: Vec<Uuid>,
    ) -> Result<Self, String> {
        let operation = operation.into();
        if job_id.is_nil() {
            return Err("Job ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        if dataset_id.is_nil() {
            return Err("Dataset ID cannot be nil".to_string());
        }
        if !matches!(operation.as_str(), "CREATE" | "UPDATE" | "DELETE") {
            return Err(format!("Invalid reconciliation operation: '{operation}'"));
        }
        if operation == "CREATE"
            && requested_name
                .as_ref()
                .map_or(true, |n| n.trim().is_empty())
        {
            return Err("Dataset name is required for CREATE".to_string());
        }
        Ok(Self {
            job_id,
            workspace_id,
            dataset_id,
            operation,
            requested_name,
            requested_description,
            requested_table_ids,
        })
    }
}

use std::collections::HashMap;

/// Command to ingest raw files into Lake tables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LakeIngestionCommand {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub raw_file_ids: Vec<Uuid>,
    pub table_names: HashMap<Uuid, String>,
}

impl LakeIngestionCommand {
    pub fn new(
        job_id: Uuid,
        workspace_id: Uuid,
        raw_file_ids: Vec<Uuid>,
        table_names: HashMap<Uuid, String>,
    ) -> Result<Self, String> {
        if job_id.is_nil() {
            return Err("Job ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        if raw_file_ids.is_empty() {
            return Err("Raw file IDs cannot be empty".to_string());
        }
        Ok(Self {
            job_id,
            workspace_id,
            raw_file_ids,
            table_names,
        })
    }
}

use crate::datasets::materialization::scope::LakeRefreshScope;

/// Command to refresh workspace Lake tables across attached environments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceLakeRefreshCommand {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub event_ids: Vec<Uuid>,
    pub scope: LakeRefreshScope,
}

impl WorkspaceLakeRefreshCommand {
    pub fn new(
        job_id: Uuid,
        workspace_id: Uuid,
        event_ids: Vec<Uuid>,
        scope: LakeRefreshScope,
    ) -> Result<Self, String> {
        if job_id.is_nil() {
            return Err("Job ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        Ok(Self {
            job_id,
            workspace_id,
            event_ids,
            scope,
        })
    }
}

/// Command to import a raw asset from Kaggle.
/// Command to import a raw asset from Kaggle.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KaggleRawImportCommand {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub dataset_ref: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub max_bytes: u64,
}

impl std::fmt::Debug for KaggleRawImportCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KaggleRawImportCommand")
            .field("job_id", &self.job_id)
            .field("workspace_id", &self.workspace_id)
            .field("dataset_ref", &self.dataset_ref)
            .field("file_name", &self.file_name)
            .field("display_name", &self.display_name)
            .field("description", &self.description)
            .field("source_metadata", &"[REDACTED/SOURCE_METADATA]")
            .field("max_bytes", &self.max_bytes)
            .finish()
    }
}

impl KaggleRawImportCommand {
    pub fn new(
        job_id: Uuid,
        workspace_id: Uuid,
        dataset_ref: impl Into<String>,
        file_name: impl Into<String>,
        display_name: impl Into<String>,
        description: Option<String>,
        source_metadata: serde_json::Value,
        max_bytes: u64,
    ) -> Result<Self, String> {
        let dataset_ref = dataset_ref.into();
        let file_name = file_name.into();
        let display_name = display_name.into();

        if job_id.is_nil() {
            return Err("Job ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        if dataset_ref.trim().is_empty() {
            return Err("Dataset ref cannot be empty".to_string());
        }
        if file_name.trim().is_empty() {
            return Err("File name cannot be empty".to_string());
        }
        if display_name.trim().is_empty() {
            return Err("Display name cannot be empty".to_string());
        }
        if let Some(obj) = source_metadata.as_object() {
            for key in obj.keys() {
                let lower = key.to_ascii_lowercase();
                if lower.contains("secret")
                    || lower.contains("token")
                    || lower.contains("password")
                    || (lower.contains("key") && lower != "dataset_ref" && lower != "source_key")
                {
                    return Err(format!(
                        "Credential-bearing field '{key}' forbidden in command payload"
                    ));
                }
            }
        }

        Ok(Self {
            job_id,
            workspace_id,
            dataset_ref,
            file_name,
            display_name,
            description,
            source_metadata,
            max_bytes,
        })
    }
}

/// Command to import a raw asset from Google Drive.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoogleDriveRawImportCommand {
    pub job_id: Uuid,
    pub workspace_id: Uuid,
    pub file_id: String,
    pub file_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub source_metadata: serde_json::Value,
    pub max_bytes: u64,
}

impl std::fmt::Debug for GoogleDriveRawImportCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleDriveRawImportCommand")
            .field("job_id", &self.job_id)
            .field("workspace_id", &self.workspace_id)
            .field("file_id", &self.file_id)
            .field("file_name", &self.file_name)
            .field("display_name", &self.display_name)
            .field("description", &self.description)
            .field("source_metadata", &"[REDACTED/SOURCE_METADATA]")
            .field("max_bytes", &self.max_bytes)
            .finish()
    }
}

impl GoogleDriveRawImportCommand {
    pub fn new(
        job_id: Uuid,
        workspace_id: Uuid,
        file_id: impl Into<String>,
        file_name: impl Into<String>,
        display_name: impl Into<String>,
        description: Option<String>,
        source_metadata: serde_json::Value,
        max_bytes: u64,
    ) -> Result<Self, String> {
        let file_id = file_id.into();
        let file_name = file_name.into();
        let display_name = display_name.into();

        if job_id.is_nil() {
            return Err("Job ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        if file_id.trim().is_empty() {
            return Err("File ID cannot be empty".to_string());
        }
        if file_name.trim().is_empty() {
            return Err("File name cannot be empty".to_string());
        }
        if display_name.trim().is_empty() {
            return Err("Display name cannot be empty".to_string());
        }
        if let Some(obj) = source_metadata.as_object() {
            for key in obj.keys() {
                let lower = key.to_ascii_lowercase();
                if lower.contains("secret") || lower.contains("token") || lower.contains("password")
                {
                    return Err(format!(
                        "Credential-bearing field '{key}' forbidden in command payload"
                    ));
                }
            }
        }

        Ok(Self {
            job_id,
            workspace_id,
            file_id,
            file_name,
            display_name,
            description,
            source_metadata,
            max_bytes,
        })
    }
}

/// Command to execute a dbt model materialization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbtMaterializationCommand {
    pub run_id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Uuid,
    pub model_id: Uuid,
    pub revision_id: Uuid,
}

impl DbtMaterializationCommand {
    pub fn new(
        run_id: Uuid,
        workspace_id: Uuid,
        project_id: Uuid,
        model_id: Uuid,
        revision_id: Uuid,
    ) -> Result<Self, String> {
        if run_id.is_nil() {
            return Err("Run ID cannot be nil".to_string());
        }
        if workspace_id.is_nil() {
            return Err("Workspace ID cannot be nil".to_string());
        }
        if project_id.is_nil() {
            return Err("Project ID cannot be nil".to_string());
        }
        if model_id.is_nil() {
            return Err("Model ID cannot be nil".to_string());
        }
        if revision_id.is_nil() {
            return Err("Revision ID cannot be nil".to_string());
        }
        Ok(Self {
            run_id,
            workspace_id,
            project_id,
            model_id,
            revision_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_commands_validation() {
        let ws_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();

        // Query Execution
        let q_cmd = QueryExecutionCommand::new(
            task_id,
            ws_id,
            "DUCKDB",
            "/tmp/lake.db",
            "SELECT 1",
            "editor",
        );
        assert!(q_cmd.is_ok());
        // Dataset Reconciliation
        let d_cmd = DatasetReconciliationCommand::new(
            task_id,
            ws_id,
            Uuid::new_v4(),
            "CREATE",
            Some("analytics".into()),
            None,
            vec![],
        );
        assert!(d_cmd.is_ok());
        assert!(DatasetReconciliationCommand::new(
            task_id,
            ws_id,
            Uuid::new_v4(),
            "INVALID",
            None,
            None,
            vec![],
        )
        .is_err());

        // Lake Ingestion
        let l_cmd = LakeIngestionCommand::new(task_id, ws_id, vec![Uuid::new_v4()], HashMap::new());
        assert!(l_cmd.is_ok());
        assert!(LakeIngestionCommand::new(task_id, ws_id, vec![], HashMap::new()).is_err());

        // Workspace Lake Refresh
        let w_cmd = WorkspaceLakeRefreshCommand::new(
            task_id,
            ws_id,
            vec![Uuid::new_v4()],
            LakeRefreshScope::FullWorkspace,
        );
        assert!(w_cmd.is_ok());
        assert!(WorkspaceLakeRefreshCommand::new(
            Uuid::nil(),
            ws_id,
            vec![],
            LakeRefreshScope::FullWorkspace
        )
        .is_err());

        // Kaggle Import & Secret Redaction
        // Kaggle Import & Secret Redaction
        let k_cmd = KaggleRawImportCommand::new(
            task_id,
            ws_id,
            "user/dataset",
            "data.csv",
            "dataset_asset",
            None,
            serde_json::json!({"provider": "kaggle", "source_key": "kaggle:user/dataset:data.csv"}),
            10_000_000,
        )
        .unwrap();
        let debug_str = format!("{k_cmd:?}");
        assert!(debug_str.contains("[REDACTED/SOURCE_METADATA]"));
        assert!(KaggleRawImportCommand::new(
            task_id,
            ws_id,
            "user/dataset",
            "data.csv",
            "dataset_asset",
            None,
            serde_json::json!({"api_token": "secret123"}),
            10_000_000,
        )
        .is_err());
        assert!(KaggleRawImportCommand::new(
            task_id,
            ws_id,
            "user/dataset",
            "data.csv",
            "dataset_asset",
            None,
            serde_json::json!({"api_key": "secret123"}),
            10_000_000,
        )
        .is_err());

        // Google Drive Import & Secret Redaction
        let g_cmd = GoogleDriveRawImportCommand::new(
            task_id,
            ws_id,
            "file_123",
            "data.csv",
            "drive_asset",
            None,
            serde_json::json!({"provider": "gdrive"}),
            10_000_000,
        )
        .unwrap();
        let g_debug_str = format!("{g_cmd:?}");
        assert!(g_debug_str.contains("[REDACTED/SOURCE_METADATA]"));
        assert!(GoogleDriveRawImportCommand::new(
            task_id,
            ws_id,
            "file_123",
            "data.csv",
            "drive_asset",
            None,
            serde_json::json!({"token": "secret-token"}),
            10_000_000,
        )
        .is_err());

        // dbt Materialization
        let dbt_cmd = DbtMaterializationCommand::new(
            task_id,
            ws_id,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        assert!(dbt_cmd.is_ok());
        assert!(DbtMaterializationCommand::new(
            Uuid::nil(),
            ws_id,
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4()
        )
        .is_err());
    }
}
