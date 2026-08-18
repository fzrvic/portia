use std::{
    collections::HashMap,
    env,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    Router,
};
use rmcp::{
    handler::server::{router::tool::ToolRouter, tool::ToolCallContext, wrapper::Parameters},
    model::*,
    service::{RequestContext, RoleServer},
    task_manager::{TaskExit, TaskManager, TaskOptions},
    tool, tool_router,
    transport::streamable_http_server::{
        session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
    },
    ErrorData as McpError, ServerHandler,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::{
    models::CreateEnvironmentReq,
    services::{lake, raw},
    AppState,
};

#[derive(Clone)]
pub struct McpServer {
    state: Arc<AppState>,
    tool_router: ToolRouter<Self>,
    tasks: TaskManager,
    import_root: Option<PathBuf>,
    task_workflows: Arc<tokio::sync::RwLock<HashMap<String, (Uuid, Option<Uuid>, String)>>>,
}

#[derive(Clone)]
struct McpAuth {
    token: Arc<Vec<u8>>,
    allowed_origins: Arc<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct CreateWorkspaceInput {
    name: String,
    description: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct DeleteWorkspaceInput {
    workspace_id: Uuid,
    expected_name: String,
    confirm: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct CreateEnvironmentInput {
    workspace_id: Uuid,
    name: String,
    provider_type: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct ExecuteSqlInput {
    workspace_id: Uuid,
    environment_id: Uuid,
    sql: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct EntityDeleteInput {
    workspace_id: Uuid,
    id: Uuid,
    expected_name: String,
    confirm: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct UploadRawInput {
    workspace_id: Uuid,
    path: String,
    name: String,
    description: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct KaggleSearchInput {
    query: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct KaggleImportInput {
    workspace_id: Uuid,
    dataset_ref: String,
    file_name: String,
    name: Option<String>,
    description: Option<String>,
    terms_acknowledged: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct DriveImportInput {
    workspace_id: Uuid,
    file_id: String,
    file_name: String,
    name: Option<String>,
    description: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct LakeImportInput {
    workspace_id: Uuid,
    raw_file_ids: Vec<Uuid>,
    #[serde(default)]
    table_names: HashMap<Uuid, String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct DatasetCreateInput {
    workspace_id: Uuid,
    name: String,
    description: Option<String>,
    lake_table_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct DatasetUpdateInput {
    workspace_id: Uuid,
    dataset_id: Uuid,
    description: Option<String>,
    lake_table_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct SaveQueryInput {
    workspace_id: Uuid,
    execution_id: Uuid,
    name: String,
    dataset_id: Option<Uuid>,
}

fn mcp_error(message: impl Into<String>) -> McpError {
    McpError::internal_error(message.into(), None)
}

fn invalid(message: impl Into<String>) -> McpError {
    McpError::invalid_params(message.into(), None)
}

fn structured<T: serde::Serialize>(value: T) -> Result<CallToolResult, McpError> {
    serde_json::to_value(value)
        .map(CallToolResult::structured)
        .map_err(|error| mcp_error(error.to_string()))
}

impl McpServer {
    pub fn new(state: Arc<AppState>, import_root: Option<PathBuf>) -> Self {
        Self {
            state,
            tool_router: Self::tool_router(),
            tasks: TaskManager::new(),
            import_root,
            task_workflows: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
        }
    }

    async fn start_query_task(&self, input: ExecuteSqlInput) -> Result<CreateTaskResult, McpError> {
        if input.sql.trim().is_empty() {
            return Err(invalid("SQL text cannot be empty"));
        }
        let environment = self
            .state
            .environment_repo
            .find(input.workspace_id, input.environment_id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Data environment not found"))?;
        let job = self
            .state
            .jobs
            .submit(input.workspace_id, &environment, input.sql, "EDITOR".into())
            .await
            .map_err(|e| match e {
                crate::services::execution::SubmitError::Database(error) => {
                    mcp_error(error.to_string())
                }
            })?;
        let workflow_input = crate::workflows::query_execution::QueryExecutionInput {
            execution_id: job.id,
            workspace_id: input.workspace_id,
            environment_provider: environment.provider_type,
            environment_db_path: environment
                .config
                .get("db_path")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            sql_text: job.sql_text.clone(),
            purpose: job.purpose.clone(),
        };
        self.state
            .temporal
            .start_query_execution(workflow_input)
            .await
            .map_err(mcp_error)?;

        let repo = self.state.query_execution_repo.clone();
        let workspace_id = input.workspace_id;
        let execution_id = job.id;
        let task = self.tasks.spawn(
            TaskOptions::new()
                .with_poll_interval_ms(500)
                .with_ttl_ms(3_600_000),
            move |ctx| {
                Box::pin(async move {
                    loop {
                        tokio::select! {
                            _ = ctx.cancelled() => return Err(TaskExit::Cancelled),
                            _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                        }
                        match repo.result(workspace_id, execution_id).await {
                            Ok(Some((status, result, _error))) if status == "COMPLETED" => {
                                return Ok(CallToolResult::structured(json!({
                                    "executionId": execution_id,
                                    "workspaceId": workspace_id,
                                    "result": result
                                })));
                            }
                            Ok(Some((status, _, error)))
                                if status == "FAILED" || status == "CANCELLED" =>
                            {
                                return Ok(CallToolResult::structured_error(json!({
                                    "executionId": execution_id,
                                    "status": status,
                                    "error": error
                                })));
                            }
                            Ok(Some(_)) => {}
                            Ok(None) => {
                                return Err(TaskExit::Error(mcp_error(
                                    "Query execution disappeared",
                                )))
                            }
                            Err(error) => {
                                return Err(TaskExit::Error(mcp_error(error.to_string())))
                            }
                        }
                    }
                })
            },
        );
        self.task_workflows.write().await.insert(
            task.task_id.clone(),
            (
                workspace_id,
                Some(execution_id),
                format!("query-execution-{execution_id}"),
            ),
        );
        Ok(CreateTaskResult::new(task))
    }

    async fn start_backend_task(
        &self,
        kind: &'static str,
        workspace_id: Uuid,
        job_id: Uuid,
    ) -> Result<CreateTaskResult, McpError> {
        let state = self.state.clone();
        let task = self.tasks.spawn(
            TaskOptions::new()
                .with_poll_interval_ms(500)
                .with_ttl_ms(7_200_000),
            move |ctx| {
                Box::pin(async move {
                    loop {
                        tokio::select! {
                            _ = ctx.cancelled() => return Err(TaskExit::Cancelled),
                            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                        }
                        let value = match kind {
                            "kaggle" => serde_json::to_value(
                                state
                                    .raw_job_repo
                                    .get_kaggle_import_job(workspace_id, job_id)
                                    .await
                                    .map_err(|e| TaskExit::Error(mcp_error(e.to_string())))?
                                    .ok_or_else(|| {
                                        TaskExit::Error(mcp_error("Kaggle job not found"))
                                    })?,
                            ),
                            "google-drive" => serde_json::to_value(
                                state
                                    .google_drive_job_repo
                                    .get_google_drive_import_job(workspace_id, job_id)
                                    .await
                                    .map_err(|e| TaskExit::Error(mcp_error(e.to_string())))?
                                    .ok_or_else(|| {
                                        TaskExit::Error(mcp_error("Google Drive job not found"))
                                    })?,
                            ),
                            "lake-import" => serde_json::to_value(
                                state
                                    .lake_job_repo
                                    .get_lake_import_job(workspace_id, job_id)
                                    .await
                                    .map_err(|e| TaskExit::Error(mcp_error(e.to_string())))?
                                    .ok_or_else(|| {
                                        TaskExit::Error(mcp_error("Lake import job not found"))
                                    })?,
                            ),
                            "dataset" => serde_json::to_value(
                                state
                                    .dataset_job_repo
                                    .get_dataset_reconciliation_job(workspace_id, job_id)
                                    .await
                                    .map_err(|e| TaskExit::Error(mcp_error(e.to_string())))?
                                    .ok_or_else(|| {
                                        TaskExit::Error(mcp_error("Dataset job not found"))
                                    })?,
                            ),
                            _ => {
                                return Err(TaskExit::Error(mcp_error("Unknown backend job kind")))
                            }
                        }
                        .map_err(|e| TaskExit::Error(mcp_error(e.to_string())))?;
                        match value
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("FAILED")
                        {
                            "COMPLETED" => return Ok(CallToolResult::structured(value)),
                            "FAILED" | "CANCELLED" => {
                                return Ok(CallToolResult::structured_error(value))
                            }
                            _ => {}
                        }
                    }
                })
            },
        );
        self.task_workflows.write().await.insert(
            task.task_id.clone(),
            (workspace_id, None, format!("{kind}-{job_id}")),
        );
        Ok(CreateTaskResult::new(task))
    }

    fn checked_import_path(&self, value: &str) -> Result<PathBuf, McpError> {
        let root = self
            .import_root
            .as_ref()
            .ok_or_else(|| invalid("MCP_IMPORT_ROOT is not configured"))?;
        let root = root
            .canonicalize()
            .map_err(|e| invalid(format!("Invalid MCP_IMPORT_ROOT: {e}")))?;
        let source = Path::new(value)
            .canonicalize()
            .map_err(|e| invalid(format!("Invalid import path: {e}")))?;
        if !source.starts_with(&root) || !source.is_file() {
            return Err(invalid(
                "Import path must be a regular file under MCP_IMPORT_ROOT",
            ));
        }
        Ok(source)
    }
}

#[tool_router]
impl McpServer {
    #[tool(description = "Create a LearnSQL workspace for the default user")]
    async fn create_workspace(
        &self,
        Parameters(p): Parameters<CreateWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        let item = self
            .state
            .workspace_repo
            .create_for_default_user(&p.name, p.description.as_deref())
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| mcp_error("No default user found"))?;
        structured(item)
    }

    #[tool(description = "Permanently delete a workspace; requires exact name confirmation")]
    async fn delete_workspace(
        &self,
        Parameters(p): Parameters<DeleteWorkspaceInput>,
    ) -> Result<CallToolResult, McpError> {
        let details = self
            .state
            .workspace_repo
            .details(p.workspace_id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Workspace not found"))?;
        if !p.confirm || details.workspace.name != p.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        let files = self
            .state
            .workspace_repo
            .delete(p.workspace_id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Workspace not found"))?;
        for asset_id in files.raw_asset_ids {
            raw::delete_asset(asset_id).await.map_err(mcp_error)?;
        }
        for environment_id in files.environment_ids {
            let _ = tokio::fs::remove_dir_all(format!("./data/env_storage/{environment_id}")).await;
        }
        let lake_dir = lake::lake_catalog(p.workspace_id)
            .parent()
            .expect("lake workspace directory")
            .to_owned();
        let _ = tokio::fs::remove_dir_all(lake_dir).await;
        crate::services::object_storage::delete_prefix(&format!("lake/{}", p.workspace_id))
            .await
            .map_err(mcp_error)?;
        structured(json!({"deleted": true, "workspaceId": p.workspace_id}))
    }

    #[tool(description = "Create a DuckDB or SQLite data environment")]
    async fn create_environment(
        &self,
        Parameters(p): Parameters<CreateEnvironmentInput>,
    ) -> Result<CallToolResult, McpError> {
        let item = self
            .state
            .environment_repo
            .create(
                p.workspace_id,
                CreateEnvironmentReq {
                    name: p.name,
                    provider_type: p.provider_type,
                    config: None,
                },
            )
            .await
            .map_err(mcp_error)?;
        structured(item)
    }

    #[tool(description = "Execute read-only SQL as a durable MCP task")]
    async fn execute_sql(
        &self,
        Parameters(_): Parameters<ExecuteSqlInput>,
    ) -> Result<CallToolResult, McpError> {
        Err(invalid(
            "This tool requires an MCP client that advertises task support",
        ))
    }

    #[tool(description = "Search configured Kaggle datasets")]
    async fn search_kaggle(
        &self,
        Parameters(p): Parameters<KaggleSearchInput>,
    ) -> Result<CallToolResult, McpError> {
        if p.query.trim().len() < 2 {
            return Err(invalid("Search query must be at least two characters"));
        }
        structured(
            self.state
                .kaggle_imports
                .search(p.query.trim())
                .await
                .map_err(mcp_error)?,
        )
    }

    #[tool(description = "Start a durable Kaggle raw-data import")]
    async fn import_kaggle(
        &self,
        Parameters(p): Parameters<KaggleImportInput>,
    ) -> Result<CallToolResult, McpError> {
        if !p.terms_acknowledged {
            return Err(invalid("Kaggle license terms must be acknowledged"));
        }
        let default_name = p
            .file_name
            .rsplit_once('.')
            .map(|x| x.0)
            .unwrap_or(&p.file_name)
            .to_string();
        let name = crate::services::dataset::validate_dataset_name(&p.name.unwrap_or(default_name))
            .map_err(invalid)?;
        let job = self
            .state
            .kaggle_imports
            .submit(
                p.workspace_id,
                p.dataset_ref,
                p.file_name,
                name,
                p.description,
            )
            .await
            .map_err(mcp_error)?;
        self.state
            .temporal
            .start_kaggle_import(crate::workflows::kaggle_import::KaggleImportInput {
                workspace_id: p.workspace_id,
                job_id: job.id,
                dataset_ref: job.dataset_ref.clone(),
                file_name: job.file_name.clone(),
                display_name: job.display_name.clone(),
                description: job.description.clone(),
                source_metadata: job.source_metadata.clone(),
                max_bytes: job.max_bytes as u64,
            })
            .await
            .map_err(mcp_error)?;
        structured(job)
    }

    #[tool(description = "Start a durable Google Drive raw-data import by file ID")]
    async fn import_google_drive(
        &self,
        Parameters(p): Parameters<DriveImportInput>,
    ) -> Result<CallToolResult, McpError> {
        let default_name = p
            .file_name
            .rsplit_once('.')
            .map(|x| x.0)
            .unwrap_or(&p.file_name)
            .to_string();
        let name = crate::services::dataset::validate_dataset_name(&p.name.unwrap_or(default_name))
            .map_err(invalid)?;
        let job = self
            .state
            .google_drive_imports
            .submit(p.workspace_id, p.file_id, name, p.description)
            .await
            .map_err(mcp_error)?;
        self.state
            .temporal
            .start_google_drive_import(
                crate::workflows::google_drive_import::GoogleDriveImportInput {
                    workspace_id: p.workspace_id,
                    job_id: job.id,
                    file_id: job.file_id.clone(),
                    file_name: job.file_name.clone(),
                    display_name: job.display_name.clone(),
                    description: job.description.clone(),
                    source_metadata: job.source_metadata.clone(),
                    max_bytes: job.max_bytes as u64,
                },
            )
            .await
            .map_err(mcp_error)?;
        structured(job)
    }

    #[tool(description = "Import an allowlisted server-side file into the Raw repository")]
    async fn upload_raw_file(
        &self,
        Parameters(p): Parameters<UploadRawInput>,
    ) -> Result<CallToolResult, McpError> {
        let source = self.checked_import_path(&p.path)?;
        let metadata = tokio::fs::metadata(&source)
            .await
            .map_err(|e| invalid(e.to_string()))?;
        if metadata.len() > raw::MAX_UPLOAD_BYTES as u64 {
            return Err(invalid("Raw upload exceeds 1 GiB"));
        }
        let file_name = source
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or_else(|| invalid("Invalid file name"))?
            .to_string();
        raw::safe_name(&file_name).map_err(invalid)?;
        let asset_id = Uuid::new_v4();
        let target = raw::original_path(asset_id, &file_name).map_err(invalid)?;
        tokio::fs::create_dir_all(target.parent().unwrap())
            .await
            .map_err(|e| mcp_error(e.to_string()))?;
        tokio::fs::copy(&source, &target)
            .await
            .map_err(|e| mcp_error(e.to_string()))?;
        let unpack = target.clone();
        tokio::task::spawn_blocking(move || raw::unpack_or_copy(asset_id, &unpack))
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .map_err(mcp_error)?;
        let files = tokio::task::spawn_blocking(move || raw::discover_raw_files(asset_id))
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .map_err(mcp_error)?;
        let item = self
            .state
            .raw_repo
            .create_raw_asset(
                asset_id,
                p.workspace_id,
                p.name,
                p.description,
                "MCP_PATH",
                source.to_string_lossy().into(),
                json!({}),
                files,
            )
            .await
            .map_err(|e| mcp_error(e.to_string()))?;
        raw::upload_asset(asset_id).await.map_err(mcp_error)?;
        let _ = tokio::fs::remove_dir_all(raw::raw_dir(asset_id)).await;
        structured(item)
    }

    #[tool(description = "Permanently delete a Raw asset; requires exact name confirmation")]
    async fn delete_raw_asset(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        let item = self
            .state
            .raw_repo
            .find_raw_asset(p.workspace_id, p.id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Raw asset not found"))?;
        if !p.confirm || item.name != p.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        self.state
            .raw_repo
            .delete_raw_asset(p.workspace_id, p.id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .map_err(invalid)?;
        raw::delete_asset(p.id).await.map_err(mcp_error)?;
        structured(json!({"deleted": true, "rawAssetId": p.id}))
    }

    #[tool(description = "Start a durable import of Raw files into Lake tables")]
    async fn import_raw_files_to_lake(
        &self,
        Parameters(p): Parameters<LakeImportInput>,
    ) -> Result<CallToolResult, McpError> {
        if p.raw_file_ids.is_empty() {
            return Err(invalid("Select at least one Raw file"));
        }
        let files = self
            .state
            .raw_repo
            .get_raw_files_by_ids(p.workspace_id, &p.raw_file_ids)
            .await
            .map_err(|e| mcp_error(e.to_string()))?;
        if files.len() != p.raw_file_ids.len() {
            return Err(invalid("A selected Raw file was not found"));
        }
        let mut names = HashMap::new();
        for file in files {
            let default = Path::new(&file.relative_path)
                .file_stem()
                .and_then(|v| v.to_str())
                .unwrap_or("table")
                .to_string();
            let name = p.table_names.get(&file.id).cloned().unwrap_or(default);
            names.insert(
                file.id,
                crate::services::dataset::validate_dataset_name(&name).map_err(invalid)?,
            );
        }
        let id = Uuid::new_v4();
        let job = self
            .state
            .lake_job_repo
            .create_lake_import_job(
                id,
                p.workspace_id,
                format!("lake-import-{id}"),
                p.raw_file_ids,
                names,
            )
            .await
            .map_err(|e| mcp_error(e.to_string()))?;
        self.state
            .temporal
            .start_lake_ingestion(crate::workflows::lake_ingestion::LakeIngestionInput {
                job_id: id,
                workspace_id: p.workspace_id,
            })
            .await
            .map_err(mcp_error)?;
        structured(job)
    }

    #[tool(description = "Permanently delete a Lake table; requires exact name confirmation")]
    async fn delete_lake_table(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        let item = self
            .state
            .lake_repo
            .find_lake_table(p.workspace_id, p.id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Lake table not found"))?;
        if !p.confirm || item.name != p.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        self.state
            .lake_repo
            .delete_lake_table(p.workspace_id, p.id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .map_err(invalid)?;
        let name = item.name;
        tokio::task::spawn_blocking(move || lake::drop_lake_table(p.workspace_id, &name))
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .map_err(mcp_error)?;
        structured(json!({"deleted": true, "lakeTableId": p.id}))
    }

    #[tool(
        description = "Save a completed editor query as a Lake table, optionally attaching it to a dataset"
    )]
    async fn save_query_as_lake_table(
        &self,
        Parameters(p): Parameters<SaveQueryInput>,
    ) -> Result<CallToolResult, McpError> {
        let response = crate::routes::lake::create_table_from_query(
            axum::extract::State(self.state.clone()),
            axum::extract::Path(p.workspace_id),
            axum::Json(crate::models::CreateLakeTableFromQueryReq {
                name: p.name,
                execution_id: p.execution_id,
                dataset_id: p.dataset_id,
            }),
        )
        .await
        .map_err(|(_, message)| invalid(message))?;
        structured(response.0)
    }

    #[tool(description = "Create a dataset and start durable reconciliation")]
    async fn create_dataset(
        &self,
        Parameters(p): Parameters<DatasetCreateInput>,
    ) -> Result<CallToolResult, McpError> {
        let name = crate::services::dataset::validate_dataset_name(&p.name).map_err(invalid)?;
        let (_, job) = crate::routes::start_reconciliation(
            &self.state,
            p.workspace_id,
            Uuid::new_v4(),
            "CREATE",
            Some(name),
            p.description,
            p.lake_table_ids,
        )
        .await
        .map_err(|(_, e)| invalid(e))?;
        structured(job.0)
    }

    #[tool(description = "Update a dataset and start durable reconciliation")]
    async fn update_dataset(
        &self,
        Parameters(p): Parameters<DatasetUpdateInput>,
    ) -> Result<CallToolResult, McpError> {
        let dataset = self
            .state
            .dataset_repo
            .find(p.workspace_id, p.dataset_id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Dataset not found"))?;
        let (_, job) = crate::routes::start_reconciliation(
            &self.state,
            p.workspace_id,
            p.dataset_id,
            "UPDATE",
            Some(dataset.name),
            p.description,
            p.lake_table_ids,
        )
        .await
        .map_err(|(_, e)| invalid(e))?;
        structured(job.0)
    }

    #[tool(
        description = "Delete a dataset through durable reconciliation; requires exact name confirmation"
    )]
    async fn delete_dataset(
        &self,
        Parameters(p): Parameters<EntityDeleteInput>,
    ) -> Result<CallToolResult, McpError> {
        let dataset = self
            .state
            .dataset_repo
            .find(p.workspace_id, p.id)
            .await
            .map_err(|e| mcp_error(e.to_string()))?
            .ok_or_else(|| invalid("Dataset not found"))?;
        if !p.confirm || dataset.name != p.expected_name {
            return Err(invalid(
                "confirm must be true and expected_name must exactly match",
            ));
        }
        let (_, job) = crate::routes::start_reconciliation(
            &self.state,
            p.workspace_id,
            p.id,
            "DELETE",
            None,
            None,
            vec![],
        )
        .await
        .map_err(|(_, e)| invalid(e))?;
        structured(job.0)
    }
}

impl ServerHandler for McpServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().enable_resources().enable_tasks().build())
            .with_instructions("Use LearnSQL resources to discover IDs before invoking tools. SQL execution is read-only.")
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        if request.name == "execute_sql" {
            if !context
                .client_capabilities()
                .is_some_and(|c| c.supports_tasks())
            {
                return Err(invalid("execute_sql requires MCP task support"));
            }
            let input: ExecuteSqlInput =
                serde_json::from_value(Value::Object(request.arguments.unwrap_or_default()))
                    .map_err(|e| invalid(e.to_string()))?;
            return self
                .start_query_task(input)
                .await
                .map(CallToolResponse::Task);
        }
        let long_kind = match request.name.as_ref() {
            "import_kaggle" => Some("kaggle"),
            "import_google_drive" => Some("google-drive"),
            "import_raw_files_to_lake" => Some("lake-import"),
            "create_dataset" | "update_dataset" | "delete_dataset" => Some("dataset"),
            _ => None,
        };
        if long_kind.is_some()
            && !context
                .client_capabilities()
                .is_some_and(|c| c.supports_tasks())
        {
            return Err(invalid("This long-running tool requires MCP task support"));
        }
        let response = self
            .tool_router
            .call(ToolCallContext::new(self, request, context))
            .await?;
        if let Some(kind) = long_kind {
            let CallToolResponse::Complete(result) = response else {
                return Ok(response);
            };
            let value = result
                .structured_content
                .ok_or_else(|| mcp_error("Backend job result was not structured"))?;
            let workspace_id = value
                .get("workspace_id")
                .and_then(Value::as_str)
                .ok_or_else(|| mcp_error("Backend job has no workspace_id"))
                .and_then(|v| {
                    Uuid::parse_str(v).map_err(|_| mcp_error("Invalid backend workspace ID"))
                })?;
            let job_id = value
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| mcp_error("Backend job has no id"))
                .and_then(|v| {
                    Uuid::parse_str(v).map_err(|_| mcp_error("Invalid backend job ID"))
                })?;
            return self
                .start_backend_task(kind, workspace_id, job_id)
                .await
                .map(CallToolResponse::Task);
        }
        Ok(response)
    }

    async fn get_task(
        &self,
        request: GetTaskParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetTaskResult, McpError> {
        Ok(GetTaskResult::new(self.tasks.get_task(&request.task_id)?))
    }

    async fn cancel_task(
        &self,
        request: CancelTaskParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<(), McpError> {
        if let Some((workspace_id, execution_id, workflow_id)) = self
            .task_workflows
            .read()
            .await
            .get(&request.task_id)
            .cloned()
        {
            let _ = self.state.temporal.cancel_workflow(&workflow_id).await;
            if let Some(execution_id) = execution_id {
                let _ = self.state.jobs.cancel(workspace_id, execution_id).await;
            }
        }
        self.tasks.cancel_task(&request.task_id)
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, McpError> {
        let json_template =
            |uri, name| ResourceTemplate::new(uri, name).with_mime_type("application/json");
        Ok(ListResourceTemplatesResult::with_all_items(vec![
            json_template("learnsql://workspaces/{workspace_id}", "workspace"),
            json_template(
                "learnsql://workspaces/{workspace_id}/environments",
                "environments",
            ),
            json_template(
                "learnsql://workspaces/{workspace_id}/environments/{environment_id}/schema",
                "environment-schema",
            ),
            json_template("learnsql://workspaces/{workspace_id}/raw", "raw-assets"),
            json_template(
                "learnsql://workspaces/{workspace_id}/raw/{asset_id}/files",
                "raw-files",
            ),
            json_template("learnsql://workspaces/{workspace_id}/lake", "lake-tables"),
            json_template("learnsql://workspaces/{workspace_id}/datasets", "datasets"),
            json_template(
                "learnsql://workspaces/{workspace_id}/executions",
                "executions",
            ),
            json_template(
                "learnsql://workspaces/{workspace_id}/executions/{execution_id}",
                "execution",
            ),
            json_template(
                "learnsql://workspaces/{workspace_id}/executions/{execution_id}/result",
                "execution-result",
            ),
        ]))
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        Ok(ListResourcesResult::with_all_items(vec![Resource::new(
            "learnsql://workspaces",
            "workspaces",
        )
        .with_mime_type("application/json")]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        let uri = request.uri.clone();
        let parts: Vec<&str> = uri.trim_start_matches("learnsql://").split('/').collect();
        let value = if uri == "learnsql://workspaces" {
            serde_json::to_value(
                self.state
                    .workspace_repo
                    .list()
                    .await
                    .map_err(|e| mcp_error(e.to_string()))?,
            )
            .map_err(|e| mcp_error(e.to_string()))?
        } else if parts.first() == Some(&"workspaces") && parts.len() >= 2 {
            let workspace_id =
                Uuid::parse_str(parts[1]).map_err(|_| invalid("Invalid workspace ID"))?;
            match parts.as_slice() {
                ["workspaces", _] => serde_json::to_value(
                    self.state
                        .workspace_repo
                        .details(workspace_id)
                        .await
                        .map_err(|e| mcp_error(e.to_string()))?
                        .ok_or_else(|| invalid("Workspace not found"))?,
                )
                .map_err(|e| mcp_error(e.to_string()))?,
                ["workspaces", _, "environments"] => serde_json::to_value(
                    self.state
                        .environment_repo
                        .list(workspace_id)
                        .await
                        .map_err(|e| mcp_error(e.to_string()))?,
                )
                .map_err(|e| mcp_error(e.to_string()))?,
                ["workspaces", _, "environments", env_id, "schema"] => {
                    let env_id =
                        Uuid::parse_str(env_id).map_err(|_| invalid("Invalid environment ID"))?;
                    let environment = self
                        .state
                        .environment_repo
                        .find(workspace_id, env_id)
                        .await
                        .map_err(|e| mcp_error(e.to_string()))?
                        .ok_or_else(|| invalid("Environment not found"))?;
                    let path = environment
                        .config
                        .get("db_path")
                        .and_then(Value::as_str)
                        .ok_or_else(|| mcp_error("Environment database path is missing"))?;
                    serde_json::to_value(
                        crate::services::sql_engine::schema(environment.provider_type, path.into())
                            .await
                            .map_err(mcp_error)?,
                    )
                    .map_err(|e| mcp_error(e.to_string()))?
                }
                ["workspaces", _, "raw"] => serde_json::to_value(
                    self.state
                        .raw_repo
                        .list_assets(workspace_id)
                        .await
                        .map_err(|e| mcp_error(e.to_string()))?,
                )
                .map_err(|e| mcp_error(e.to_string()))?,
                ["workspaces", _, "raw", asset_id, "files"] => {
                    let asset_id =
                        Uuid::parse_str(asset_id).map_err(|_| invalid("Invalid asset ID"))?;
                    self.state
                        .raw_repo
                        .find_raw_asset(workspace_id, asset_id)
                        .await
                        .map_err(|e| mcp_error(e.to_string()))?
                        .ok_or_else(|| invalid("Raw asset not found"))?;
                    serde_json::to_value(
                        self.state
                            .raw_repo
                            .list_files(asset_id)
                            .await
                            .map_err(|e| mcp_error(e.to_string()))?,
                    )
                    .map_err(|e| mcp_error(e.to_string()))?
                }
                ["workspaces", _, "lake"] => serde_json::to_value(
                    self.state
                        .lake_repo
                        .list_lake_tables(workspace_id)
                        .await
                        .map_err(|e| mcp_error(e.to_string()))?,
                )
                .map_err(|e| mcp_error(e.to_string()))?,
                ["workspaces", _, "datasets"] => serde_json::to_value(
                    self.state
                        .dataset_repo
                        .list(workspace_id)
                        .await
                        .map_err(|e| mcp_error(e.to_string()))?,
                )
                .map_err(|e| mcp_error(e.to_string()))?,
                ["workspaces", _, "executions"] => serde_json::to_value(
                    self.state
                        .query_execution_repo
                        .list(workspace_id)
                        .await
                        .map_err(|e| mcp_error(e.to_string()))?,
                )
                .map_err(|e| mcp_error(e.to_string()))?,
                ["workspaces", _, "executions", execution_id] => serde_json::to_value(
                    self.state
                        .query_execution_repo
                        .get(
                            workspace_id,
                            Uuid::parse_str(execution_id)
                                .map_err(|_| invalid("Invalid execution ID"))?,
                        )
                        .await
                        .map_err(|e| mcp_error(e.to_string()))?
                        .ok_or_else(|| invalid("Execution not found"))?,
                )
                .map_err(|e| mcp_error(e.to_string()))?,
                ["workspaces", _, "executions", execution_id, "result"] => serde_json::to_value(
                    self.state
                        .query_execution_repo
                        .result(
                            workspace_id,
                            Uuid::parse_str(execution_id)
                                .map_err(|_| invalid("Invalid execution ID"))?,
                        )
                        .await
                        .map_err(|e| mcp_error(e.to_string()))?
                        .ok_or_else(|| invalid("Execution not found"))?,
                )
                .map_err(|e| mcp_error(e.to_string()))?,
                _ => {
                    return Err(McpError::resource_not_found(
                        "Unknown LearnSQL resource",
                        None,
                    ))
                }
            }
        } else {
            return Err(McpError::resource_not_found(
                "Unknown LearnSQL resource",
                None,
            ));
        };
        let text = serde_json::to_string_pretty(&value).map_err(|e| mcp_error(e.to_string()))?;
        Ok(ReadResourceResult::new(vec![
            ResourceContents::text(text, uri).with_mime_type("application/json")
        ])
        .into())
    }
}

async fn authorize(
    auth: axum::extract::State<McpAuth>,
    request: Request<Body>,
    next: Next,
) -> Response {
    if let Some(origin) = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
    {
        if !auth.allowed_origins.iter().any(|allowed| allowed == origin) {
            return (StatusCode::FORBIDDEN, "Origin is not allowed").into_response();
        }
    }
    let supplied = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default()
        .as_bytes();
    let valid = token_matches(auth.token.as_slice(), supplied);
    if !valid {
        let mut response = (StatusCode::UNAUTHORIZED, "Invalid MCP bearer token").into_response();
        response.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            header::HeaderValue::from_static("Bearer"),
        );
        return response;
    }
    next.run(request).await
}

fn token_matches(expected: &[u8], supplied: &[u8]) -> bool {
    supplied.len() == expected.len() && bool::from(supplied.ct_eq(expected))
}

pub fn router(state: Arc<AppState>) -> Option<Router> {
    let token = env::var("MCP_API_TOKEN").ok()?.trim().as_bytes().to_vec();
    if token.is_empty() {
        return None;
    }
    let import_root = env::var("MCP_IMPORT_ROOT")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from);
    let origins = env::var("MCP_ALLOWED_ORIGINS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .collect();
    let server = McpServer::new(state, import_root);
    let service = StreamableHttpService::new(
        move || Ok(server.clone()),
        LocalSessionManager::default().into(),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true),
    );
    let auth = McpAuth {
        token: Arc::new(token),
        allowed_origins: Arc::new(origins),
    };
    Some(
        Router::new()
            .nest_service("/mcp", service)
            .layer(middleware::from_fn_with_state(auth, authorize)),
    )
}

#[cfg(test)]
mod tests {
    use super::token_matches;

    #[test]
    fn bearer_tokens_require_an_exact_match() {
        assert!(token_matches(b"correct-secret", b"correct-secret"));
        assert!(!token_matches(b"correct-secret", b"wrong-secret"));
        assert!(!token_matches(b"correct-secret", b"correct-secret-extra"));
        assert!(!token_matches(b"correct-secret", b""));
    }
}
