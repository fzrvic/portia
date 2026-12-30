"""CLI helper to execute and replay OrchestratorSmokeWorkflow against Temporal."""
from __future__ import annotations

import argparse
import asyncio
import json
import sys
from pathlib import Path
from typing import Any

from temporalio.client import Client, WorkflowHistory
from temporalio.worker import Replayer

from .config import OrchestratorConfig
from .contracts.smoke import SMOKE_WORKFLOW_NAME, SmokeWorkflowInput
from .workflows import OrchestratorSmokeWorkflow


def _to_jsonable(value: Any) -> Any:
    if hasattr(value, "__dict__"):
        return {k: _to_jsonable(v) for k, v in vars(value).items()}
    return value


async def _run_smoke(args: argparse.Namespace) -> int:
    config = OrchestratorConfig.from_env()
    task_queue = args.task_queue or config.task_queue
    client = await Client.connect(
        config.temporal_address,
        namespace=config.temporal_namespace,
        identity=f"portia-orchestrator-smoke-cli",
    )
    handle = await client.start_workflow(
        SMOKE_WORKFLOW_NAME,
        SmokeWorkflowInput(message=args.message),
        id=args.workflow_id,
        task_queue=task_queue,
    )
    result = await handle.result()
    history = await handle.fetch_history()
    history_json = history.to_json()

    summary = {
        "status": "completed",
        "workflow_id": handle.id,
        "run_id": handle.result_run_id,
        "task_queue": task_queue,
        "result": _to_jsonable(result),
    }

    if args.history_out == "-":
        print(json.dumps(summary), file=sys.stderr)
        sys.stdout.write(history_json)
    else:
        if args.history_out:
            Path(args.history_out).write_text(history_json, encoding="utf-8")
        print(json.dumps(summary))
    return 0


async def _replay_smoke(args: argparse.Namespace) -> int:
    if args.history_in == "-":
        raw_json = sys.stdin.read()
    else:
        raw_json = Path(args.history_in).read_text(encoding="utf-8")
    history = WorkflowHistory.from_json(args.workflow_id, raw_json)
    replayer = Replayer(workflows=[OrchestratorSmokeWorkflow])
    await replayer.replay_workflow(history)
    print(json.dumps({"status": "replayed", "workflow_id": args.workflow_id}))
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Run or replay OrchestratorSmokeWorkflow")
    subparsers = parser.add_subparsers(dest="command", required=True)

    run_parser = subparsers.add_parser("run", help="Run smoke workflow and export history")
    run_parser.add_argument("--workflow-id", required=True)
    run_parser.add_argument("--message", required=True)
    run_parser.add_argument("--task-queue", default=None)
    run_parser.add_argument("--history-out", default=None)

    replay_parser = subparsers.add_parser("replay", help="Replay saved smoke workflow history")
    replay_parser.add_argument("--workflow-id", required=True)
    replay_parser.add_argument("--history-in", required=True)

    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.command == "run":
        return asyncio.run(_run_smoke(args))
    if args.command == "replay":
        return asyncio.run(_replay_smoke(args))
    raise ValueError(f"Unsupported command: {args.command}")


if __name__ == "__main__":
    raise SystemExit(main())
