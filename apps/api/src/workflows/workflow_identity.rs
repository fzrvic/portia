use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpectedTaskKind {
    KaggleRawImport,
    GoogleDriveRawImport,
    LakeIngestion,
    DatasetReconciliation,
    QueryExecution,
    WorkspaceLakeRefresh,
    DbtMaterialization,
}

impl ExpectedTaskKind {
    /// Authoritative deterministic workflow ID prefix
    pub fn workflow_prefix(&self) -> &'static str {
        match self {
            ExpectedTaskKind::KaggleRawImport => "kaggle-import-",
            ExpectedTaskKind::GoogleDriveRawImport => "google-drive-import-",
            ExpectedTaskKind::LakeIngestion => "lake-import-",
            ExpectedTaskKind::DatasetReconciliation => "dataset-reconciliation-",
            ExpectedTaskKind::QueryExecution => "query-execution-",
            ExpectedTaskKind::WorkspaceLakeRefresh => "workspace-lake-refresh-",
            ExpectedTaskKind::DbtMaterialization => "dbt-materialization-",
        }
    }

    pub fn format_workflow_id(&self, task_id: Uuid) -> String {
        format!("{}{}", self.workflow_prefix(), task_id)
    }

    /// Legacy MCP prefix that diverged before centralization
    pub fn legacy_mcp_prefix(&self) -> Option<&'static str> {
        match self {
            ExpectedTaskKind::KaggleRawImport => Some("kaggle-"),
            ExpectedTaskKind::GoogleDriveRawImport => Some("google-drive-"),
            ExpectedTaskKind::LakeIngestion => Some("lake-import-"),
            ExpectedTaskKind::DatasetReconciliation => Some("dataset-"),
            ExpectedTaskKind::QueryExecution => Some("query-execution-"),
            ExpectedTaskKind::WorkspaceLakeRefresh => None,
            ExpectedTaskKind::DbtMaterialization => Some("dbt-materialization-"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workflow_identity_prefixes_table() {
        let task_id = Uuid::parse_str("abcdef01-2345-6789-abcd-ef0123456789").unwrap();
        let test_cases = [
            (
                ExpectedTaskKind::KaggleRawImport,
                "kaggle-import-",
                "kaggle-import-abcdef01-2345-6789-abcd-ef0123456789",
                Some("kaggle-abcdef01-2345-6789-abcd-ef0123456789"),
            ),
            (
                ExpectedTaskKind::GoogleDriveRawImport,
                "google-drive-import-",
                "google-drive-import-abcdef01-2345-6789-abcd-ef0123456789",
                Some("google-drive-abcdef01-2345-6789-abcd-ef0123456789"),
            ),
            (
                ExpectedTaskKind::LakeIngestion,
                "lake-import-",
                "lake-import-abcdef01-2345-6789-abcd-ef0123456789",
                Some("lake-import-abcdef01-2345-6789-abcd-ef0123456789"),
            ),
            (
                ExpectedTaskKind::DatasetReconciliation,
                "dataset-reconciliation-",
                "dataset-reconciliation-abcdef01-2345-6789-abcd-ef0123456789",
                Some("dataset-abcdef01-2345-6789-abcd-ef0123456789"),
            ),
            (
                ExpectedTaskKind::QueryExecution,
                "query-execution-",
                "query-execution-abcdef01-2345-6789-abcd-ef0123456789",
                Some("query-execution-abcdef01-2345-6789-abcd-ef0123456789"),
            ),
            (
                ExpectedTaskKind::WorkspaceLakeRefresh,
                "workspace-lake-refresh-",
                "workspace-lake-refresh-abcdef01-2345-6789-abcd-ef0123456789",
                None,
            ),
            (
                ExpectedTaskKind::DbtMaterialization,
                "dbt-materialization-",
                "dbt-materialization-abcdef01-2345-6789-abcd-ef0123456789",
                Some("dbt-materialization-abcdef01-2345-6789-abcd-ef0123456789"),
            ),
        ];

        for (kind, expected_prefix, expected_workflow_id, legacy_mcp_id) in test_cases {
            assert_eq!(kind.workflow_prefix(), expected_prefix);
            assert_eq!(kind.format_workflow_id(task_id), expected_workflow_id);

            if let Some(mcp_id) = legacy_mcp_id {
                let mcp_prefix = kind.legacy_mcp_prefix().unwrap();
                let constructed_legacy_mcp_id = format!("{}{}", mcp_prefix, task_id);
                assert_eq!(constructed_legacy_mcp_id, mcp_id);
                if matches!(
                    kind,
                    ExpectedTaskKind::KaggleRawImport
                        | ExpectedTaskKind::GoogleDriveRawImport
                        | ExpectedTaskKind::DatasetReconciliation
                ) {
                    assert_ne!(
                        constructed_legacy_mcp_id, expected_workflow_id,
                        "Legacy MCP prefix for {:?} should differ from authoritative launcher prefix",
                        kind
                    );
                } else {
                    assert_eq!(
                        constructed_legacy_mcp_id, expected_workflow_id,
                        "Authoritative prefix should match for {:?}",
                        kind
                    );
                }
            }
        }
    }
}
