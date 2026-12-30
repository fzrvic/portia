"""Cross-language contract tests verifying Python contracts against shared catalog.json."""
from __future__ import annotations

import json
import unittest
from pathlib import Path
from uuid import UUID

from portia_orchestrator.contracts import (
    COMMAND_PARSERS,
    DBT_RUNNER_TASK_QUEUE,
    MAX_DISPATCH_ATTEMPTS,
    PYTHON_TASK_QUEUE,
    RUST_TASK_QUEUE,
    TEMPORAL_NAMESPACE,
    WORKFLOW_POLICIES,
    DatasetReconciliationCommand,
    DatasetReconciliationInput,
    DatasetReconciliationOutput,
    DbtMaterializationCommand,
    DbtMaterializationInput,
    DbtMaterializationOutput,
    DbtRunRequest,
    DbtRunResult,
    DispatchStatus,
    DurableTaskId,
    DurableTaskKind,
    GoogleDriveImportOutput,
    GoogleDriveRawImportCommand,
    KaggleImportOutput,
    KaggleRawImportCommand,
    LakeIngestionCommand,
    LakeIngestionInput,
    LakeIngestionOutput,
    LakeRefreshScope,
    QueryExecutionCommand,
    QueryExecutionOutput,
    TaskStatus,
    UrlImportIdentity,
    WorkflowDispatchEnvelope,
    WorkflowExecutionStatus,
    WorkspaceLakeRefreshCommand,
    parse_activity_input,
)

CATALOG_PATH = (
    Path(__file__).resolve().parents[2]
    / "api"
    / "tests"
    / "fixtures"
    / "workflow_contracts"
    / "catalog.json"
)


class SharedWorkflowContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))

    def test_queues_dispatch_and_status_tables(self) -> None:
        temporal = self.catalog["temporal"]
        self.assertEqual(temporal["namespace"], TEMPORAL_NAMESPACE)
        self.assertEqual(temporal["rust_task_queue"], RUST_TASK_QUEUE)
        self.assertEqual(temporal["python_task_queue"], PYTHON_TASK_QUEUE)
        self.assertEqual(temporal["dbt_runner_task_queue"], DBT_RUNNER_TASK_QUEUE)

        dispatch = self.catalog["dispatch_policy"]
        self.assertEqual(dispatch["max_attempts"], MAX_DISPATCH_ATTEMPTS)
        for status_name in dispatch["statuses"]:
            status = DispatchStatus.parse(status_name)
            self.assertEqual(status.value, status_name)
            self.assertEqual(status.can_lease, status_name in dispatch["leasable_statuses"])
            self.assertEqual(status.is_terminal, status_name in dispatch["terminal_statuses"])

        task_statuses = self.catalog["task_statuses"]
        all_values = task_statuses["values"]
        for raw_from in all_values:
            status = TaskStatus.parse(raw_from)
            self.assertEqual(status.is_active, raw_from in task_statuses["active"])
            self.assertEqual(status.is_terminal, raw_from in task_statuses["terminal"])
            allowed = set(task_statuses["allowed_transitions"][raw_from])
            for raw_to in all_values:
                self.assertEqual(
                    status.can_transition_to(TaskStatus.parse(raw_to)),
                    raw_to in allowed,
                    f"transition {raw_from} -> {raw_to} mismatch",
                )

        exec_statuses = self.catalog["workflow_execution_statuses"]
        for raw_status in exec_statuses["values"]:
            parsed = WorkflowExecutionStatus.parse(raw_status)
            self.assertEqual(parsed.value, raw_status)
            self.assertEqual(parsed.is_terminal, raw_status in exec_statuses["terminal"])

        for invalid_wf_id in self.catalog["invalid_workflow_ids"]:
            with self.assertRaises(ValueError, msg=f"should reject {invalid_wf_id!r}"):
                DurableTaskKind.parse_workflow_id(invalid_wf_id)

        for invalid_kind in self.catalog["invalid_task_kinds"]:
            with self.assertRaises(ValueError, msg=f"should reject {invalid_kind!r}"):
                DurableTaskKind.parse(invalid_kind)

        envelope_raw = self.catalog["outbox_envelope_example"]
        envelope = WorkflowDispatchEnvelope.from_dict(envelope_raw)
        self.assertEqual(envelope.orchestrator, "rust")
        self.assertEqual(envelope.task_queue, RUST_TASK_QUEUE)
        self.assertEqual(envelope.to_dict(), envelope_raw)
        cmd = QueryExecutionCommand.from_dict(envelope.command_payload)
        self.assertEqual(cmd.to_dict(), envelope_raw["command_payload"])

        legacy_raw = {
            k: v for k, v in envelope_raw.items() if k not in ("orchestrator", "task_queue")
        }
        legacy_envelope = WorkflowDispatchEnvelope.from_dict(legacy_raw)
        self.assertEqual(legacy_envelope.orchestrator, "rust")
        self.assertEqual(legacy_envelope.task_queue, RUST_TASK_QUEUE)
        self.assertEqual(legacy_envelope.to_dict(), envelope_raw)

        py_envelope_raw = self.catalog["outbox_envelope_python_example"]
        py_envelope = WorkflowDispatchEnvelope.from_dict(py_envelope_raw)
        self.assertEqual(py_envelope.orchestrator, "python")
        self.assertEqual(py_envelope.task_queue, PYTHON_TASK_QUEUE)
        self.assertEqual(py_envelope.to_dict(), py_envelope_raw)

        for bad_orchestrator, bad_queue in [
            ("unknown", RUST_TASK_QUEUE),
            ("rust", PYTHON_TASK_QUEUE),
            ("python", ""),
            ("python", "   "),
            ("python", RUST_TASK_QUEUE),
            ("python", DBT_RUNNER_TASK_QUEUE),
            ("python", " portia-jobs-py-v1 "),
        ]:
            bad = dict(envelope_raw, orchestrator=bad_orchestrator, task_queue=bad_queue)
            with self.subTest(orchestrator=bad_orchestrator, task_queue=bad_queue):
                with self.assertRaises(ValueError):
                    WorkflowDispatchEnvelope.from_dict(bad)

        kaggle_wf = next(
            wf for wf in self.catalog["workflows"] if wf["task_kind"] == "kaggle_raw_import"
        )
        source_key_payload = dict(kaggle_wf["command_input"])
        source_key_payload["source_metadata"] = {"provider": "kaggle", "source_key": "k/ds/data.csv"}
        parsed_source_key = KaggleRawImportCommand.from_dict(source_key_payload)
        self.assertEqual(parsed_source_key.source_metadata["source_key"], "k/ds/data.csv")
        for forbidden_key in ("api_key", "api_token"):
            bad_kaggle = dict(kaggle_wf["command_input"])
            bad_kaggle["source_metadata"] = {forbidden_key: "redacted-dummy"}
            with self.assertRaises(ValueError):
                KaggleRawImportCommand.from_dict(bad_kaggle)

    def test_all_eight_workflows_match_shared_catalog(self) -> None:
        workflows = self.catalog["workflows"]
        self.assertEqual(len(workflows), 8)
        seen: set[DurableTaskKind] = set()

        for wf in workflows:
            kind = DurableTaskKind.parse(wf["task_kind"])
            self.assertEqual(kind.value, wf["task_kind"])
            self.assertNotIn(kind, seen)
            seen.add(kind)

            for alias in wf["task_kind_aliases"]:
                self.assertEqual(DurableTaskKind.parse(alias), kind)

            self.assertEqual(kind.workflow_prefix, wf["workflow_prefix"])
            self.assertEqual(kind.legacy_mcp_prefix, wf["legacy_mcp_prefix"])

            task_id = UUID(wf["sample_task_id"])
            workspace_id = UUID(wf["sample_workspace_id"])
            expected_wf_id = wf["sample_workflow_id"]
            self.assertEqual(kind.format_workflow_id(task_id), expected_wf_id)
            self.assertEqual(DurableTaskKind.parse_workflow_id(expected_wf_id), (kind, task_id))
            self.assertEqual(
                DurableTaskId(kind=kind, workspace_id=workspace_id, task_id=task_id).workflow_id,
                expected_wf_id,
            )

            self.assertEqual(wf["queues"]["rust"], RUST_TASK_QUEUE)
            self.assertEqual(wf["queues"]["python"], PYTHON_TASK_QUEUE)

            policy = WORKFLOW_POLICIES[kind]
            self.assertEqual(policy.rust_workflow_name, wf["rust_workflow_name"])
            self.assertEqual(policy.execution_timeout_seconds, wf["execution_timeout_seconds"])
            self.assertEqual(policy.command_schema_version, wf["command_schema_version"])
            self.assertEqual(len(policy.activities), len(wf["activities"]))

            for act_policy, act_raw in zip(policy.activities, wf["activities"]):
                self.assertEqual(act_policy.name, act_raw["name"])
                self.assertEqual(act_policy.task_queue, act_raw["task_queue"])
                self.assertEqual(
                    act_policy.start_to_close_timeout_seconds,
                    act_raw["start_to_close_timeout_seconds"],
                )
                self.assertEqual(
                    act_policy.heartbeat_timeout_seconds,
                    act_raw["heartbeat_timeout_seconds"],
                )
                self.assertEqual(
                    act_policy.runner_heartbeat_interval_seconds,
                    act_raw.get("runner_heartbeat_interval_seconds"),
                )
                retry_raw = act_raw["retry_policy"]
                self.assertEqual(
                    act_policy.retry_policy.initial_interval_seconds,
                    retry_raw["initial_interval_seconds"],
                )
                self.assertEqual(
                    act_policy.retry_policy.backoff_coefficient,
                    retry_raw["backoff_coefficient"],
                )
                self.assertEqual(
                    act_policy.retry_policy.maximum_interval_seconds,
                    retry_raw["maximum_interval_seconds"],
                )
                self.assertEqual(
                    act_policy.retry_policy.maximum_attempts,
                    retry_raw["maximum_attempts"],
                )

            parser = COMMAND_PARSERS[kind]
            parsed_cmd = parser.from_dict(wf["command_input"])
            self.assertEqual(parsed_cmd.to_dict(), wf["command_input"])

            for alt in wf["alternate_command_inputs"]:
                parsed_alt = parser.from_dict(alt)
                self.assertEqual(parsed_alt.to_dict(), alt)
                if kind == DurableTaskKind.WORKSPACE_LAKE_REFRESH:
                    self.assertFalse(parsed_alt.scope.is_full_workspace)

            for invalid in wf["invalid_command_examples"]:
                with self.subTest(workflow=kind.value, case=invalid["name"]):
                    with self.assertRaises(ValueError) as ctx:
                        parser.from_dict(invalid["payload"])
                    self.assertIn(invalid["expected_error_substring"], str(ctx.exception))

            self._assert_typed_round_trips(kind, wf)

        self.assertEqual(seen, set(DurableTaskKind))

    def _assert_typed_round_trips(self, kind: DurableTaskKind, wf: dict) -> None:
        activities = wf["activities"]
        if kind == DurableTaskKind.KAGGLE_RAW_IMPORT:
            cmd = KaggleRawImportCommand.from_dict(wf["workflow_input"])
            self.assertNotIn("provider", repr(cmd))
            self.assertIn("[REDACTED/SOURCE_METADATA]", repr(cmd))
            self.assertEqual(KaggleImportOutput.from_dict(wf["workflow_output"]).to_dict(), wf["workflow_output"])
            self.assertIsInstance(parse_activity_input(kind, activities[0]["legacy_input_example"]), UUID)
            self.assertIsInstance(parse_activity_input(kind, activities[0]["command_input_example"]), KaggleRawImportCommand)
        elif kind == DurableTaskKind.GOOGLE_DRIVE_RAW_IMPORT:
            cmd = GoogleDriveRawImportCommand.from_dict(wf["workflow_input"])
            self.assertIn("[REDACTED/SOURCE_METADATA]", repr(cmd))
            self.assertEqual(GoogleDriveImportOutput.from_dict(wf["workflow_output"]).to_dict(), wf["workflow_output"])
            self.assertIsInstance(parse_activity_input(kind, activities[0]["legacy_input_example"]), UUID)
            self.assertIsInstance(parse_activity_input(kind, activities[0]["command_input_example"]), GoogleDriveRawImportCommand)
        elif kind == DurableTaskKind.URL_RAW_IMPORT:
            self.assertEqual(UrlImportIdentity.from_dict(wf["workflow_input"]).to_dict(), wf["workflow_input"])
            self.assertIsNone(wf["workflow_output"])
        elif kind == DurableTaskKind.LAKE_INGESTION:
            self.assertEqual(LakeIngestionInput.from_dict(wf["legacy_workflow_input"]).to_dict(), wf["legacy_workflow_input"])
            self.assertEqual(LakeIngestionInput.from_dict(wf["workflow_input"]).to_dict(), wf["workflow_input"])
            self.assertEqual(LakeIngestionOutput.from_dict(wf["workflow_output"]).to_dict(), wf["workflow_output"])
            self.assertIsInstance(parse_activity_input(kind, activities[0]["legacy_input_example"]), UUID)
            self.assertIsInstance(parse_activity_input(kind, activities[0]["command_input_example"]), LakeIngestionCommand)
        elif kind == DurableTaskKind.DATASET_RECONCILIATION:
            self.assertEqual(DatasetReconciliationInput.from_dict(wf["legacy_workflow_input"]).to_dict(), wf["legacy_workflow_input"])
            self.assertEqual(DatasetReconciliationInput.from_dict(wf["workflow_input"]).to_dict(), wf["workflow_input"])
            self.assertEqual(DatasetReconciliationOutput.from_dict(wf["workflow_output"]).to_dict(), wf["workflow_output"])
            self.assertIsInstance(parse_activity_input(kind, activities[0]["legacy_input_example"]), UUID)
            self.assertIsInstance(parse_activity_input(kind, activities[0]["command_input_example"]), DatasetReconciliationCommand)
        elif kind == DurableTaskKind.QUERY_EXECUTION:
            self.assertEqual(QueryExecutionOutput.from_dict(wf["workflow_output"]).to_dict(), wf["workflow_output"])
            self.assertEqual(
                QueryExecutionOutput.from_dict(wf["workflow_output_error_example"]).to_dict(),
                wf["workflow_output_error_example"],
            )
            self.assertIsInstance(parse_activity_input(kind, activities[0]["legacy_input_example"]), UUID)
            self.assertIsInstance(parse_activity_input(kind, activities[0]["command_input_example"]), QueryExecutionCommand)
        elif kind == DurableTaskKind.WORKSPACE_LAKE_REFRESH:
            full = WorkspaceLakeRefreshCommand.from_dict(wf["legacy_workflow_input"])
            self.assertTrue(full.scope.is_full_workspace)
            self.assertEqual(full.to_dict(), wf["legacy_workflow_input"])
            targeted = parse_activity_input(kind, activities[0]["command_input_example"])
            self.assertIsInstance(targeted, WorkspaceLakeRefreshCommand)
            self.assertIsInstance(targeted.scope, LakeRefreshScope)
            self.assertFalse(targeted.scope.is_full_workspace)
            self.assertIsNone(wf["workflow_output"])
        elif kind == DurableTaskKind.DBT_MATERIALIZATION:
            self.assertEqual(DbtMaterializationInput.from_dict(wf["legacy_workflow_input"]).to_dict(), wf["legacy_workflow_input"])
            self.assertEqual(DbtMaterializationInput.from_dict(wf["workflow_input"]).to_dict(), wf["workflow_input"])
            self.assertEqual(DbtMaterializationOutput.from_dict(wf["workflow_output"]).to_dict(), wf["workflow_output"])
            self.assertIsInstance(parse_activity_input(kind, activities[0]["legacy_input_example"]), UUID)
            self.assertIsInstance(parse_activity_input(kind, activities[0]["command_input_example"]), DbtMaterializationCommand)
            self.assertEqual(DbtRunRequest.from_dict(activities[0]["output_example"]).to_dict(), activities[0]["output_example"])
            self.assertEqual(DbtRunRequest.from_dict(activities[1]["command_input_example"]).to_dict(), activities[1]["command_input_example"])
            self.assertEqual(DbtRunResult.from_dict(activities[1]["output_example"]).to_dict(), activities[1]["output_example"])
            promote_input = activities[2]["command_input_example"]
            self.assertIsInstance(UUID(promote_input[0]), UUID)
            self.assertEqual(DbtRunResult.from_dict(promote_input[1]).to_dict(), promote_input[1])
            fail_input = activities[3]["command_input_example"]
            self.assertIsInstance(UUID(fail_input[0]), UUID)
            self.assertIsInstance(fail_input[1], str)


if __name__ == "__main__":
    unittest.main()
