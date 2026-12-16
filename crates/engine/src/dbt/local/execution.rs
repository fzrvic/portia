//! dbt owns staging, validation and promotion. Infrastructure owns only job lifecycle.
use super::{
    artifacts::LocalDbtArtifacts,
    model::BuildInput,
    promotion::{LocalDbtPromotion, PromotionIdentity},
    repository::LocalDbtRepository,
};
use crate::{
    local_runtime::{
        cancellation::Cancellation,
        model::LocalTask,
        runner::{TaskContext, TaskExecutor, TaskFailure, TaskSuccess},
    },
    workspaces::provisioning::WorkspaceFiles,
};
use serde_json::{json, Value};
use std::{path::Path, sync::Arc};
pub trait LocalDbtProcess: Send + Sync {
    fn run(&self, request: &Path, log: &Path, cancellation: &Cancellation) -> Result<(), String>;
}
pub trait LocalDbtSnapshot: Send + Sync {
    fn stage(
        &self,
        active: &Path,
        snapshot: &Path,
        cancellation: &Cancellation,
    ) -> Result<(), String>;
}
pub struct LocalDbtExecutor {
    repository: Arc<dyn LocalDbtRepository>,
    files: Arc<WorkspaceFiles>,
    artifacts: LocalDbtArtifacts,
    process: Arc<dyn LocalDbtProcess>,
    promotion: Arc<dyn LocalDbtPromotion>,
    snapshot: Arc<dyn LocalDbtSnapshot>,
}
impl LocalDbtExecutor {
    pub fn new(
        repository: Arc<dyn LocalDbtRepository>,
        files: Arc<WorkspaceFiles>,
        process: Arc<dyn LocalDbtProcess>,
        promotion: Arc<dyn LocalDbtPromotion>,
        snapshot: Arc<dyn LocalDbtSnapshot>,
    ) -> Self {
        Self {
            repository,
            artifacts: LocalDbtArtifacts::new(files.clone()),
            files,
            process,
            promotion,
            snapshot,
        }
    }
}
impl TaskExecutor for LocalDbtExecutor {
    fn execute(&self, task: &LocalTask, context: &TaskContext) -> Result<TaskSuccess, TaskFailure> {
        let input: BuildInput =
            serde_json::from_value(task.payload.clone()).map_err(|e| e.to_string())?;
        let revision = self.repository.revision(
            task.workspace_id,
            input.project_id,
            Some(input.revision_id),
        )?;
        let model = revision
            .models
            .iter()
            .find(|m| m.id == input.model_id)
            .ok_or_else(|| "Model missing from dbt revision".to_string())?;
        let directory = self.artifacts.create(task.workspace_id, task.id)?;
        let active = self.files.database(task.workspace_id)?;
        context.checkpoint(json!({"phase":"snapshotting"}))?;
        let snapshot = directory.join("snapshot.duckdb");
        self.snapshot
            .stage(&active, &snapshot, &context.cancellation)?;
        let request = directory.join("request.json");
        LocalDbtArtifacts::write_json(
            &request,
            &json!({"directory":directory,"snapshot":snapshot,"revision":revision,"model_id":model.id,"run_id":task.id,"workspace_id":task.workspace_id}),
        )?;
        context.checkpoint(json!({"phase":"building","model":model.name}))?;
        self.process.run(
            &request,
            &directory.join("runtime.log"),
            &context.cancellation,
        )?;
        validate_artifacts(&directory, &model.name)?;
        context.checkpoint(json!({"phase":"promoting","model":model.name}))?;
        let identity = PromotionIdentity {
            task_id: task.id,
            project_id: input.project_id,
            revision_id: input.revision_id,
            model_id: input.model_id,
            model_name: model.name.clone(),
        };
        let result = self.promotion.promote(
            &active,
            &directory.join("materialized.duckdb"),
            &identity,
            &context.cancellation,
        )?;
        // No fallible writes after the promotion commit. Recovery consults its receipt.
        Ok(TaskSuccess::committed(result))
    }
}
fn validate_artifacts(directory: &Path, model: &str) -> Result<(), String> {
    let read = |name: &str| -> Result<Value, String> {
        let path = directory.join("artifacts").join(name);
        if path.canonicalize().map_err(|e| e.to_string())? != path {
            return Err("dbt artifact must not be a symbolic link".into());
        }
        serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())
    };
    let manifest = read("manifest.json")?;
    let results = read("run_results.json")?;
    let nodes = manifest["nodes"]
        .as_object()
        .ok_or("dbt manifest has no nodes")?;
    let matches = nodes
        .iter()
        .filter(|(_, n)| n["resource_type"] == "model" && n["name"] == model)
        .collect::<Vec<_>>();
    if matches.len() != 1 {
        return Err("dbt manifest must contain exactly one requested model".into());
    }
    let (id, node) = matches[0];
    if node["alias"] != model
        || node["schema"] != "dbt_output"
        || !node["original_file_path"]
            .as_str()
            .is_some_and(|path| path.starts_with("models/") || path.starts_with("models\\"))
    {
        return Err("dbt manifest relation differs from the requested model".into());
    }
    let entries = results["results"]
        .as_array()
        .ok_or("dbt run results are missing")?;
    if !entries
        .iter()
        .any(|r| r["unique_id"] == id.as_str() && r["status"] == "success")
        || entries
            .iter()
            .any(|r| !matches!(r["status"].as_str(), Some("success" | "pass")))
    {
        return Err("dbt build or tests did not complete successfully".into());
    }
    let database = directory.join("materialized.duckdb");
    if database.canonicalize().map_err(|e| e.to_string())? != database {
        return Err("dbt output database must not be a symbolic link".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_manifest_model_paths_from_both_platforms() {
        let directory = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(directory.join("artifacts")).unwrap();
        let directory = directory.canonicalize().unwrap();
        std::fs::write(directory.join("materialized.duckdb"), []).unwrap();
        let id = "model.portia.orders";
        LocalDbtArtifacts::write_json(
            &directory.join("artifacts/run_results.json"),
            &json!({"results": [{"unique_id": id, "status": "success"}]}),
        )
        .unwrap();
        for (path, valid) in [
            ("models/orders.sql", true),
            (r"models\orders.sql", true),
            (r"other\orders.sql", false),
        ] {
            LocalDbtArtifacts::write_json(
                &directory.join("artifacts/manifest.json"),
                &json!({"nodes": {(id): {
                    "resource_type": "model", "name": "orders", "alias": "orders",
                    "schema": "dbt_output", "original_file_path": path
                }}}),
            )
            .unwrap();
            assert_eq!(
                validate_artifacts(&directory, "orders").is_ok(),
                valid,
                "{path}"
            );
            std::fs::remove_file(directory.join("artifacts/manifest.json")).unwrap();
        }
        std::fs::remove_dir_all(directory).unwrap();
    }
}
