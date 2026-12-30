use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::Duration;

use portia_api::datasets::materialization::scope::LakeRefreshScope;
use portia_api::datasets::materialization::service::WorkspaceLakeRefreshInput;
use portia_api::dbt::runner::{DbtRunRequest, DbtRunResult};
use portia_api::raw_assets::url::model::UrlImportIdentity;
use portia_api::temporal::commands::{
    DatasetReconciliationCommand, DbtMaterializationCommand, GoogleDriveRawImportCommand,
    KaggleRawImportCommand, LakeIngestionCommand, QueryExecutionCommand,
    WorkspaceLakeRefreshCommand,
};
use portia_api::temporal::dispatch::dispatch::MAX_DISPATCH_ATTEMPTS;
use portia_api::temporal::identity::ExpectedTaskKind;
use portia_api::temporal::status::{DispatchStatus, TaskStatus};
use portia_api::temporal::task_dispatch::WorkflowDispatchEnvelope;
use portia_api::temporal::task_identity::{DurableTaskId, DurableTaskKind};
use portia_api::temporal::workflow_execution::WorkflowExecutionStatus;
use portia_api::workflows::activities::{
    DatasetReconciliationActivityInput, DbtMaterializationPrepareActivityInput,
    GoogleDriveImportActivityInput, KaggleImportActivityInput, LakeIngestionActivityInput,
    QueryExecutionActivityInput, WorkspaceLakeRefreshActivityInput,
};
use portia_api::workflows::dataset_reconciliation::{
    DatasetReconciliationInput, DatasetReconciliationOutput,
};
use portia_api::workflows::dbt_materialization::{
    DbtMaterializationInput, DbtMaterializationOutput,
};
use portia_api::workflows::google_drive_import::{GoogleDriveImportInput, GoogleDriveImportOutput};
use portia_api::workflows::kaggle_import::{KaggleImportInput, KaggleImportOutput};
use portia_api::workflows::lake_ingestion::{LakeIngestionInput, LakeIngestionOutput};
use portia_api::workflows::query_execution::{QueryExecutionInput, QueryExecutionOutput};
use portia_api::workflows::{
    dbt_materialization_activity_options, dbt_runner_activity_options, job_activity_options,
    DBT_RUNNER_TASK_QUEUE, JOB_TASK_QUEUE,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

fn load_catalog() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/workflow_contracts/catalog.json");
    let raw = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    serde_json::from_str(&raw).expect("catalog.json must be valid JSON")
}

fn assert_round_trip<T>(value: &Value, label: &str) -> T
where
    T: DeserializeOwned + Serialize,
{
    let typed: T = serde_json::from_value(value.clone())
        .unwrap_or_else(|e| panic!("{label}: failed to deserialize: {e}"));
    let reencoded = serde_json::to_value(&typed)
        .unwrap_or_else(|e| panic!("{label}: failed to re-serialize: {e}"));
    assert_eq!(reencoded, *value, "{label}: round-trip JSON mismatch");
    typed
}

fn assert_activity_options(
    activity: &Value,
    actual: temporalio_sdk::ActivityOptions,
    label: &str,
) {
    let expected_start_to_close = Duration::from_secs(
        activity["start_to_close_timeout_seconds"]
            .as_u64()
            .expect("start_to_close_timeout_seconds"),
    );
    let expected_heartbeat = Duration::from_secs(
        activity["heartbeat_timeout_seconds"]
            .as_u64()
            .expect("heartbeat_timeout_seconds"),
    );
    let expected_queue = activity["task_queue"].as_str();
    let retry_spec = &activity["retry_policy"];

    assert_eq!(
        actual.close_timeouts,
        temporalio_workflow::ActivityCloseTimeouts::StartToClose(expected_start_to_close),
        "{label}: start_to_close_timeout mismatch"
    );
    assert_eq!(
        actual.heartbeat_timeout,
        Some(expected_heartbeat),
        "{label}: heartbeat_timeout mismatch"
    );
    assert_eq!(
        actual.task_queue.as_deref(),
        expected_queue,
        "{label}: task_queue mismatch"
    );

    let retry = actual.retry_policy.expect("retry_policy must be set");
    assert_eq!(
        retry.initial_interval.expect("initial_interval").seconds,
        retry_spec["initial_interval_seconds"].as_i64().unwrap(),
        "{label}: initial_interval mismatch"
    );
    assert_eq!(
        retry.backoff_coefficient,
        retry_spec["backoff_coefficient"].as_f64().unwrap(),
        "{label}: backoff_coefficient mismatch"
    );
    assert_eq!(
        retry.maximum_interval.expect("maximum_interval").seconds,
        retry_spec["maximum_interval_seconds"].as_i64().unwrap(),
        "{label}: maximum_interval mismatch"
    );
    assert_eq!(
        retry.maximum_attempts,
        retry_spec["maximum_attempts"].as_i64().unwrap() as i32,
        "{label}: maximum_attempts mismatch"
    );
}

fn expected_legacy_kind(kind: DurableTaskKind) -> Option<ExpectedTaskKind> {
    match kind {
        DurableTaskKind::KaggleRawImport => Some(ExpectedTaskKind::KaggleRawImport),
        DurableTaskKind::GoogleDriveRawImport => Some(ExpectedTaskKind::GoogleDriveRawImport),
        DurableTaskKind::UrlRawImport => None,
        DurableTaskKind::LakeIngestion => Some(ExpectedTaskKind::LakeIngestion),
        DurableTaskKind::DatasetReconciliation => Some(ExpectedTaskKind::DatasetReconciliation),
        DurableTaskKind::QueryExecution => Some(ExpectedTaskKind::QueryExecution),
        DurableTaskKind::WorkspaceLakeRefresh => Some(ExpectedTaskKind::WorkspaceLakeRefresh),
        DurableTaskKind::DbtMaterialization => Some(ExpectedTaskKind::DbtMaterialization),
    }
}

fn parse_uuid(value: &Value, field: &str) -> Uuid {
    Uuid::parse_str(value[field].as_str().expect(field)).expect("valid UUID")
}

fn parse_opt_string(value: &Value, field: &str) -> Option<String> {
    match &value[field] {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => panic!("{field}: expected string or null, got {other}"),
    }
}

fn parse_uuid_vec(value: &Value, field: &str) -> Vec<Uuid> {
    value[field]
        .as_array()
        .expect(field)
        .iter()
        .map(|item| Uuid::parse_str(item.as_str().expect("uuid string")).expect("valid UUID"))
        .collect()
}

fn validate_command_payload(kind: DurableTaskKind, payload: &Value) -> Result<(), String> {
    match kind {
        DurableTaskKind::KaggleRawImport => KaggleRawImportCommand::new(
            parse_uuid(payload, "job_id"),
            parse_uuid(payload, "workspace_id"),
            payload["dataset_ref"].as_str().unwrap(),
            payload["file_name"].as_str().unwrap(),
            payload["display_name"].as_str().unwrap(),
            parse_opt_string(payload, "description"),
            payload["source_metadata"].clone(),
            payload["max_bytes"].as_u64().unwrap(),
        )
        .map(|_| ()),
        DurableTaskKind::GoogleDriveRawImport => GoogleDriveRawImportCommand::new(
            parse_uuid(payload, "job_id"),
            parse_uuid(payload, "workspace_id"),
            payload["file_id"].as_str().unwrap(),
            payload["file_name"].as_str().unwrap(),
            payload["display_name"].as_str().unwrap(),
            parse_opt_string(payload, "description"),
            payload["source_metadata"].clone(),
            payload["max_bytes"].as_u64().unwrap(),
        )
        .map(|_| ()),
        DurableTaskKind::UrlRawImport => {
            let _: UrlImportIdentity =
                serde_json::from_value(payload.clone()).map_err(|e| e.to_string())?;
            Ok(())
        }
        DurableTaskKind::LakeIngestion => {
            let table_names: HashMap<Uuid, String> =
                serde_json::from_value(payload["table_names"].clone()).unwrap();
            LakeIngestionCommand::new(
                parse_uuid(payload, "job_id"),
                parse_uuid(payload, "workspace_id"),
                parse_uuid_vec(payload, "raw_file_ids"),
                table_names,
            )
            .map(|_| ())
        }
        DurableTaskKind::DatasetReconciliation => DatasetReconciliationCommand::new(
            parse_uuid(payload, "job_id"),
            parse_uuid(payload, "workspace_id"),
            parse_uuid(payload, "dataset_id"),
            payload["operation"].as_str().unwrap(),
            parse_opt_string(payload, "requested_name"),
            parse_opt_string(payload, "requested_description"),
            parse_uuid_vec(payload, "requested_table_ids"),
        )
        .map(|_| ()),
        DurableTaskKind::QueryExecution => QueryExecutionCommand::new(
            parse_uuid(payload, "execution_id"),
            parse_uuid(payload, "workspace_id"),
            payload["environment_provider"].as_str().unwrap(),
            payload["environment_db_path"].as_str().unwrap(),
            payload["sql_text"].as_str().unwrap(),
            payload["purpose"].as_str().unwrap(),
        )
        .map(|_| ()),
        DurableTaskKind::WorkspaceLakeRefresh => {
            let scope: LakeRefreshScope = serde_json::from_value(payload["scope"].clone()).unwrap();
            WorkspaceLakeRefreshCommand::new(
                parse_uuid(payload, "job_id"),
                parse_uuid(payload, "workspace_id"),
                parse_uuid_vec(payload, "event_ids"),
                scope,
            )
            .map(|_| ())
        }
        DurableTaskKind::DbtMaterialization => DbtMaterializationCommand::new(
            parse_uuid(payload, "run_id"),
            parse_uuid(payload, "workspace_id"),
            parse_uuid(payload, "project_id"),
            parse_uuid(payload, "model_id"),
            parse_uuid(payload, "revision_id"),
        )
        .map(|_| ()),
    }
}

#[test]
fn shared_catalog_queues_and_status_contracts_match_rust() {
    let catalog = load_catalog();
    assert_eq!(catalog["schema_version"].as_i64(), Some(1));
    assert_eq!(catalog["temporal"]["rust_task_queue"], JOB_TASK_QUEUE);
    assert_eq!(
        catalog["temporal"]["dbt_runner_task_queue"],
        DBT_RUNNER_TASK_QUEUE
    );
    assert_eq!(catalog["temporal"]["python_task_queue"], "portia-jobs-py-v1");
    assert_eq!(
        catalog["dispatch_policy"]["max_attempts"].as_i64(),
        Some(MAX_DISPATCH_ATTEMPTS as i64)
    );

    for status_str in catalog["dispatch_policy"]["statuses"].as_array().unwrap() {
        let s = status_str.as_str().unwrap();
        let status: DispatchStatus = s.parse().unwrap();
        assert_eq!(status.as_str(), s);
        let leasable = catalog["dispatch_policy"]["leasable_statuses"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some(s));
        let terminal = catalog["dispatch_policy"]["terminal_statuses"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some(s));
        assert_eq!(status.can_lease(), leasable);
        assert_eq!(status.is_terminal(), terminal);
    }

    let task_statuses = &catalog["task_statuses"];
    let values: Vec<&str> = task_statuses["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    for from in &values {
        let from_status: TaskStatus = from.parse().unwrap();
        assert_eq!(from_status.as_str(), *from);
        let is_active = task_statuses["active"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some(*from));
        let is_terminal = task_statuses["terminal"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some(*from));
        assert_eq!(from_status.is_active(), is_active);
        assert_eq!(from_status.is_terminal(), is_terminal);
        let allowed: HashSet<&str> = task_statuses["allowed_transitions"][*from]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        for to in &values {
            let to_status: TaskStatus = to.parse().unwrap();
            assert_eq!(
                from_status.can_transition_to(to_status),
                allowed.contains(to),
                "transition {from} -> {to} mismatch"
            );
        }
    }

    let wf_exec = &catalog["workflow_execution_statuses"];
    for val in wf_exec["values"].as_array().unwrap() {
        let parsed: WorkflowExecutionStatus = serde_json::from_value(val.clone()).unwrap();
        let reencoded = serde_json::to_value(parsed).unwrap();
        assert_eq!(reencoded, *val);
        let expected_terminal = wf_exec["terminal"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == val);
        assert_eq!(parsed.is_terminal(), expected_terminal);
    }

    for invalid_wf in catalog["invalid_workflow_ids"].as_array().unwrap() {
        assert!(
            DurableTaskKind::parse_workflow_id(invalid_wf.as_str().unwrap()).is_err(),
            "expected invalid workflow ID: {invalid_wf}"
        );
    }
    for invalid_kind in catalog["invalid_task_kinds"].as_array().unwrap() {
        assert!(
            invalid_kind.as_str().unwrap().parse::<DurableTaskKind>().is_err(),
            "expected invalid task kind: {invalid_kind}"
        );
    }

    let envelope: WorkflowDispatchEnvelope =
        serde_json::from_value(catalog["outbox_envelope_example"].clone())
            .expect("outbox envelope must deserialize");
    assert_eq!(envelope.schema_version, 1);
    assert_eq!(envelope.task_kind, DurableTaskKind::QueryExecution);
    assert_eq!(envelope.status, DispatchStatus::Pending);
    assert_eq!(
        envelope.orchestrator,
        portia_api::temporal::routing::DispatchOrchestrator::Rust
    );
    assert_eq!(envelope.task_queue, JOB_TASK_QUEUE);
    assert_eq!(
        serde_json::to_value(&envelope).unwrap(),
        catalog["outbox_envelope_example"]
    );
    let _: QueryExecutionCommand = serde_json::from_value(envelope.command_payload).unwrap();

    let mut legacy_json = catalog["outbox_envelope_example"].clone();
    legacy_json.as_object_mut().unwrap().remove("orchestrator");
    legacy_json.as_object_mut().unwrap().remove("task_queue");
    let legacy_envelope: WorkflowDispatchEnvelope =
        serde_json::from_value(legacy_json).expect("legacy outbox envelope must default route");
    assert_eq!(
        legacy_envelope.orchestrator,
        portia_api::temporal::routing::DispatchOrchestrator::Rust
    );
    assert_eq!(legacy_envelope.task_queue, JOB_TASK_QUEUE);

    let py_envelope: WorkflowDispatchEnvelope =
        serde_json::from_value(catalog["outbox_envelope_python_example"].clone())
            .expect("python outbox envelope must deserialize");
    assert_eq!(
        py_envelope.orchestrator,
        portia_api::temporal::routing::DispatchOrchestrator::Python
    );
    assert_eq!(py_envelope.task_queue, "portia-jobs-py-v1");
    assert_eq!(
        serde_json::to_value(&py_envelope).unwrap(),
        catalog["outbox_envelope_python_example"]
    );

    for (orchestrator, queue) in [
        (
            portia_api::temporal::routing::DispatchOrchestrator::Rust,
            "portia-jobs-py-v1",
        ),
        (
            portia_api::temporal::routing::DispatchOrchestrator::Python,
            "",
        ),
        (
            portia_api::temporal::routing::DispatchOrchestrator::Python,
            "   ",
        ),
        (
            portia_api::temporal::routing::DispatchOrchestrator::Python,
            JOB_TASK_QUEUE,
        ),
        (
            portia_api::temporal::routing::DispatchOrchestrator::Python,
            DBT_RUNNER_TASK_QUEUE,
        ),
        (
            portia_api::temporal::routing::DispatchOrchestrator::Python,
            " portia-jobs-py-v1 ",
        ),
    ] {
        assert!(
            portia_api::temporal::routing::WorkflowRoute::new(orchestrator, queue).is_err(),
            "expected invalid route ({orchestrator}, {queue:?}) to be rejected"
        );
    }

    let ok_kaggle = KaggleRawImportCommand::new(
        Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap(),
        Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap(),
        "example-owner/example-dataset",
        "data.csv",
        "Example Kaggle Dataset",
        None,
        serde_json::json!({"provider": "kaggle", "source_key": "k/ds/data.csv"}),
        1024,
    )
    .expect("source_key must be allowed in KaggleRawImportCommand");
    assert_eq!(ok_kaggle.source_metadata["source_key"], "k/ds/data.csv");
    for forbidden_key in ["api_key", "api_token"] {
        assert!(KaggleRawImportCommand::new(
            Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap(),
            Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap(),
            "example-owner/example-dataset",
            "data.csv",
            "Example Kaggle Dataset",
            None,
            serde_json::json!({forbidden_key: "redacted-dummy"}),
            1024,
        )
        .is_err());
    }
}

#[test]
fn shared_catalog_covers_all_eight_workflows_and_round_trips_payloads() {
    let catalog = load_catalog();
    let workflows = catalog["workflows"].as_array().expect("workflows array");
    assert_eq!(workflows.len(), 8, "catalog must list all eight workflows");

    let expected_kinds: HashSet<DurableTaskKind> = [
        DurableTaskKind::KaggleRawImport,
        DurableTaskKind::GoogleDriveRawImport,
        DurableTaskKind::UrlRawImport,
        DurableTaskKind::LakeIngestion,
        DurableTaskKind::DatasetReconciliation,
        DurableTaskKind::QueryExecution,
        DurableTaskKind::WorkspaceLakeRefresh,
        DurableTaskKind::DbtMaterialization,
    ]
    .into_iter()
    .collect();
    let mut seen_kinds = HashSet::new();

    for wf in workflows {
        let kind_str = wf["task_kind"].as_str().unwrap();
        let kind: DurableTaskKind = kind_str.parse().unwrap();
        assert_eq!(kind.as_str(), kind_str);
        assert!(seen_kinds.insert(kind), "duplicate workflow {kind_str}");

        for alias in wf["task_kind_aliases"].as_array().unwrap() {
            assert_eq!(
                alias.as_str().unwrap().parse::<DurableTaskKind>().unwrap(),
                kind,
                "alias {alias} mismatch"
            );
        }

        let prefix = wf["workflow_prefix"].as_str().unwrap();
        assert_eq!(kind.workflow_prefix(), prefix);
        let task_id = parse_uuid(wf, "sample_task_id");
        let workspace_id = parse_uuid(wf, "sample_workspace_id");
        let expected_wf_id = wf["sample_workflow_id"].as_str().unwrap();
        assert_eq!(kind.format_workflow_id(task_id), expected_wf_id);
        let identity = DurableTaskId::new(kind, workspace_id, task_id);
        assert_eq!(identity.workflow_id(), expected_wf_id);
        assert_eq!(
            DurableTaskKind::parse_workflow_id(expected_wf_id).unwrap(),
            (kind, task_id)
        );

        let expected_mcp = wf["legacy_mcp_prefix"].as_str();
        if let Some(legacy_kind) = expected_legacy_kind(kind) {
            assert_eq!(legacy_kind.workflow_prefix(), prefix);
            assert_eq!(legacy_kind.legacy_mcp_prefix(), expected_mcp);
        } else {
            assert_eq!(expected_mcp, None);
        }

        assert_eq!(wf["queues"]["rust"], JOB_TASK_QUEUE);
        assert_eq!(wf["queues"]["python"], "portia-jobs-py-v1");
        assert_eq!(wf["command_schema_version"].as_i64(), Some(1));

        // Valid command constructor check
        validate_command_payload(kind, &wf["command_input"])
            .unwrap_or_else(|e| panic!("{kind_str}: valid command rejected: {e}"));

        // Alternate command inputs (e.g., LakeRefreshScope::Tables)
        for alt in wf["alternate_command_inputs"].as_array().unwrap() {
            validate_command_payload(kind, alt)
                .unwrap_or_else(|e| panic!("{kind_str}: alternate command rejected: {e}"));
        }

        // Invalid command constructor checks
        for invalid in wf["invalid_command_examples"].as_array().unwrap() {
            if invalid.get("rust_validates").and_then(Value::as_bool) == Some(false) {
                continue;
            }
            let err = validate_command_payload(kind, &invalid["payload"])
                .expect_err(&format!("{kind_str}/{}: expected rejection", invalid["name"]));
            let substr = invalid["expected_error_substring"].as_str().unwrap();
            assert!(
                err.contains(substr),
                "{kind_str}/{}: expected error containing '{substr}', got '{err}'",
                invalid["name"]
            );
        }

        let activities = wf["activities"].as_array().unwrap();
        let expected_wf_name = wf["rust_workflow_name"].as_str().unwrap();
        match kind {
            DurableTaskKind::KaggleRawImport => {
                assert_eq!(
                    portia_api::workflows::kaggle_import::KaggleImportWorkflow::name(),
                    expected_wf_name
                );
                assert_round_trip::<KaggleImportInput>(&wf["workflow_input"], kind_str);
                assert_round_trip::<KaggleRawImportCommand>(&wf["command_input"], kind_str);
                assert_round_trip::<KaggleImportOutput>(&wf["workflow_output"], kind_str);
                assert_eq!(activities.len(), 1);
                assert_eq!(
                    portia_api::workflows::activities::JobActivities::run_kaggle_import.name(),
                    activities[0]["name"].as_str().unwrap()
                );
                assert_activity_options(&activities[0], job_activity_options(15, 3), kind_str);
                assert_round_trip::<KaggleImportActivityInput>(
                    &activities[0]["command_input_example"],
                    "run_kaggle_import command",
                );
                assert_round_trip::<KaggleImportActivityInput>(
                    &activities[0]["legacy_input_example"],
                    "run_kaggle_import legacy",
                );
                assert_round_trip::<KaggleImportOutput>(
                    &activities[0]["output_example"],
                    "run_kaggle_import output",
                );
            }
            DurableTaskKind::GoogleDriveRawImport => {
                assert_eq!(
                    portia_api::workflows::google_drive_import::GoogleDriveImportWorkflow::name(),
                    expected_wf_name
                );
                assert_round_trip::<GoogleDriveImportInput>(&wf["workflow_input"], kind_str);
                assert_round_trip::<GoogleDriveRawImportCommand>(&wf["command_input"], kind_str);
                assert_round_trip::<GoogleDriveImportOutput>(&wf["workflow_output"], kind_str);
                assert_eq!(activities.len(), 1);
                assert_eq!(
                    portia_api::workflows::activities::JobActivities::run_google_drive_import.name(),
                    activities[0]["name"].as_str().unwrap()
                );
                assert_activity_options(&activities[0], job_activity_options(15, 3), kind_str);
                assert_round_trip::<GoogleDriveImportActivityInput>(
                    &activities[0]["command_input_example"],
                    "run_google_drive_import command",
                );
                assert_round_trip::<GoogleDriveImportActivityInput>(
                    &activities[0]["legacy_input_example"],
                    "run_google_drive_import legacy",
                );
                assert_round_trip::<GoogleDriveImportOutput>(
                    &activities[0]["output_example"],
                    "run_google_drive_import output",
                );
            }
            DurableTaskKind::UrlRawImport => {
                assert_eq!(
                    portia_api::workflows::url_import::UrlImportWorkflow::name(),
                    expected_wf_name
                );
                assert_round_trip::<UrlImportIdentity>(&wf["workflow_input"], kind_str);
                assert_round_trip::<UrlImportIdentity>(&wf["command_input"], kind_str);
                assert!(wf["workflow_output"].is_null());
                assert_eq!(activities.len(), 2);
                assert_eq!(
                    portia_api::workflows::activities::JobActivities::run_url_import.name(),
                    activities[0]["name"].as_str().unwrap()
                );
                assert_eq!(
                    portia_api::workflows::activities::JobActivities::finalize_failed_url_import.name(),
                    activities[1]["name"].as_str().unwrap()
                );
                for act in activities {
                    assert_activity_options(act, job_activity_options(15, 3), kind_str);
                    assert_round_trip::<UrlImportIdentity>(
                        &act["command_input_example"],
                        act["name"].as_str().unwrap(),
                    );
                    assert!(act["legacy_input_example"].is_null());
                    assert!(act["output_example"].is_null());
                }
            }
            DurableTaskKind::LakeIngestion => {
                assert_eq!(
                    portia_api::workflows::lake_ingestion::LakeIngestionWorkflow::name(),
                    expected_wf_name
                );
                assert_round_trip::<LakeIngestionInput>(&wf["workflow_input"], kind_str);
                let legacy: LakeIngestionInput =
                    serde_json::from_value(wf["legacy_workflow_input"].clone()).unwrap();
                assert_eq!(legacy.job_id, task_id);
                assert!(legacy.raw_file_ids.is_none());
                assert!(legacy.table_names.is_none());
                assert_round_trip::<LakeIngestionCommand>(&wf["command_input"], kind_str);
                assert_round_trip::<LakeIngestionOutput>(&wf["workflow_output"], kind_str);
                assert_eq!(activities.len(), 1);
                assert_eq!(
                    portia_api::workflows::activities::JobActivities::run_lake_import.name(),
                    activities[0]["name"].as_str().unwrap()
                );
                assert_activity_options(&activities[0], job_activity_options(15, 3), kind_str);
                assert_round_trip::<LakeIngestionActivityInput>(
                    &activities[0]["command_input_example"],
                    "run_lake_import command",
                );
                assert_round_trip::<LakeIngestionActivityInput>(
                    &activities[0]["legacy_input_example"],
                    "run_lake_import legacy",
                );
                assert_round_trip::<LakeIngestionOutput>(
                    &activities[0]["output_example"],
                    "run_lake_import output",
                );
            }
            DurableTaskKind::DatasetReconciliation => {
                assert_eq!(
                    portia_api::workflows::dataset_reconciliation::DatasetReconciliationWorkflow::name(),
                    expected_wf_name
                );
                assert_round_trip::<DatasetReconciliationInput>(&wf["workflow_input"], kind_str);
                let legacy: DatasetReconciliationInput =
                    serde_json::from_value(wf["legacy_workflow_input"].clone()).unwrap();
                assert_eq!(legacy.job_id, task_id);
                assert!(legacy.dataset_id.is_none());
                assert!(legacy.operation.is_none());
                assert_round_trip::<DatasetReconciliationCommand>(&wf["command_input"], kind_str);
                assert_round_trip::<DatasetReconciliationOutput>(&wf["workflow_output"], kind_str);
                assert_eq!(activities.len(), 1);
                assert_eq!(
                    portia_api::workflows::activities::JobActivities::run_dataset_reconciliation.name(),
                    activities[0]["name"].as_str().unwrap()
                );
                assert_activity_options(&activities[0], job_activity_options(15, 3), kind_str);
                assert_round_trip::<DatasetReconciliationActivityInput>(
                    &activities[0]["command_input_example"],
                    "run_dataset_reconciliation command",
                );
                assert_round_trip::<DatasetReconciliationActivityInput>(
                    &activities[0]["legacy_input_example"],
                    "run_dataset_reconciliation legacy",
                );
                assert_round_trip::<DatasetReconciliationOutput>(
                    &activities[0]["output_example"],
                    "run_dataset_reconciliation output",
                );
            }
            DurableTaskKind::QueryExecution => {
                assert_eq!(
                    portia_api::workflows::query_execution::QueryExecutionWorkflow::name(),
                    expected_wf_name
                );
                assert_round_trip::<QueryExecutionInput>(&wf["workflow_input"], kind_str);
                assert_round_trip::<QueryExecutionCommand>(&wf["command_input"], kind_str);
                assert_round_trip::<QueryExecutionOutput>(&wf["workflow_output"], kind_str);
                assert_round_trip::<QueryExecutionOutput>(
                    &wf["workflow_output_error_example"],
                    "query_execution error output",
                );
                assert_eq!(activities.len(), 1);
                assert_eq!(
                    portia_api::workflows::activities::JobActivities::run_query_execution.name(),
                    activities[0]["name"].as_str().unwrap()
                );
                assert_activity_options(&activities[0], job_activity_options(10, 2), kind_str);
                assert_round_trip::<QueryExecutionActivityInput>(
                    &activities[0]["command_input_example"],
                    "run_query_execution command",
                );
                assert_round_trip::<QueryExecutionActivityInput>(
                    &activities[0]["legacy_input_example"],
                    "run_query_execution legacy",
                );
                assert_round_trip::<QueryExecutionOutput>(
                    &activities[0]["output_example"],
                    "run_query_execution output",
                );
            }
            DurableTaskKind::WorkspaceLakeRefresh => {
                assert_eq!(
                    portia_api::workflows::workspace_lake_refresh::WorkspaceLakeRefreshWorkflow::name(),
                    expected_wf_name
                );
                assert_round_trip::<WorkspaceLakeRefreshInput>(&wf["workflow_input"], kind_str);
                assert_round_trip::<WorkspaceLakeRefreshInput>(
                    &wf["legacy_workflow_input"],
                    "workspace_lake_refresh legacy",
                );
                assert_round_trip::<WorkspaceLakeRefreshCommand>(&wf["command_input"], kind_str);
                for alt in wf["alternate_command_inputs"].as_array().unwrap() {
                    let parsed = assert_round_trip::<WorkspaceLakeRefreshCommand>(
                        alt,
                        "workspace_lake_refresh alternate",
                    );
                    assert!(matches!(parsed.scope, LakeRefreshScope::Tables(_)));
                }
                assert!(wf["workflow_output"].is_null());
                assert_eq!(activities.len(), 1);
                assert_eq!(
                    portia_api::workflows::activities::JobActivities::run_workspace_lake_refresh.name(),
                    activities[0]["name"].as_str().unwrap()
                );
                assert_activity_options(&activities[0], job_activity_options(15, 3), kind_str);
                assert_round_trip::<WorkspaceLakeRefreshActivityInput>(
                    &activities[0]["command_input_example"],
                    "run_workspace_lake_refresh command",
                );
                assert_round_trip::<WorkspaceLakeRefreshActivityInput>(
                    &activities[0]["legacy_input_example"],
                    "run_workspace_lake_refresh legacy",
                );
                assert!(activities[0]["output_example"].is_null());
            }
            DurableTaskKind::DbtMaterialization => {
                assert_eq!(
                    portia_api::workflows::dbt_materialization::DbtMaterializationWorkflow::name(),
                    expected_wf_name
                );
                assert_round_trip::<DbtMaterializationInput>(&wf["workflow_input"], kind_str);
                let legacy: DbtMaterializationInput =
                    serde_json::from_value(wf["legacy_workflow_input"].clone()).unwrap();
                assert_eq!(legacy.run_id, task_id);
                assert!(legacy.workspace_id.is_none());
                assert_round_trip::<DbtMaterializationCommand>(&wf["command_input"], kind_str);
                assert_round_trip::<DbtMaterializationOutput>(&wf["workflow_output"], kind_str);
                assert_eq!(activities.len(), 4);
                assert_eq!(
                    portia_api::workflows::activities::JobActivities::prepare_dbt_materialization.name(),
                    activities[0]["name"].as_str().unwrap()
                );
                let dbt_wf_src = fs::read_to_string(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("src/workflows/dbt_materialization.rs"),
                )
                .unwrap();
                assert!(
                    dbt_wf_src.contains(&format!(
                        "#[activity(name = \"{}\")]",
                        activities[1]["name"].as_str().unwrap()
                    )),
                    "portia.dbt.execute activity name missing in dbt_materialization.rs"
                );
                assert_eq!(
                    portia_api::workflows::activities::JobActivities::promote_dbt_materialization.name(),
                    activities[2]["name"].as_str().unwrap()
                );
                assert_eq!(
                    portia_api::workflows::activities::JobActivities::fail_dbt_materialization.name(),
                    activities[3]["name"].as_str().unwrap()
                );
                assert_activity_options(
                    &activities[0],
                    dbt_materialization_activity_options(),
                    "prepare_dbt_materialization",
                );
                assert_round_trip::<DbtMaterializationPrepareActivityInput>(
                    &activities[0]["command_input_example"],
                    "prepare_dbt_materialization command",
                );
                assert_round_trip::<DbtMaterializationPrepareActivityInput>(
                    &activities[0]["legacy_input_example"],
                    "prepare_dbt_materialization legacy",
                );
                assert_round_trip::<DbtRunRequest>(
                    &activities[0]["output_example"],
                    "prepare_dbt_materialization output",
                );
                assert_activity_options(
                    &activities[1],
                    dbt_runner_activity_options(),
                    "portia.dbt.execute",
                );
                assert_round_trip::<DbtRunRequest>(
                    &activities[1]["command_input_example"],
                    "portia.dbt.execute input",
                );
                assert_round_trip::<DbtRunResult>(
                    &activities[1]["output_example"],
                    "portia.dbt.execute output",
                );
                assert_activity_options(
                    &activities[2],
                    dbt_materialization_activity_options(),
                    "promote_dbt_materialization",
                );
                assert_round_trip::<(Uuid, DbtRunResult)>(
                    &activities[2]["command_input_example"],
                    "promote_dbt_materialization input",
                );
                assert_activity_options(
                    &activities[3],
                    dbt_materialization_activity_options(),
                    "fail_dbt_materialization",
                );
                assert_round_trip::<(Uuid, String)>(
                    &activities[3]["command_input_example"],
                    "fail_dbt_materialization input",
                );
            }
        }
    }

    assert_eq!(seen_kinds, expected_kinds);
}
