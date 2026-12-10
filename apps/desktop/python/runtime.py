"""Frozen Python entrypoint. No system interpreter or dbt executable is used."""
import argparse
import json
from pathlib import Path

from runner_validation import validate_materialization_artifacts


def run(request_path: Path) -> None:
    from dbt.cli.main import dbtRunner

    payload = json.loads(request_path.read_text(encoding="utf-8"))
    if "revision" in payload:
        from local_execution import execute
        execute(payload)
        return
    directory = Path(payload["directory"]).resolve(strict=True)
    database = Path(payload["database"]).resolve(strict=True)
    if database.parent != directory or database.name != "run.duckdb":
        raise ValueError("dbt accepts only a private run database")
    project = directory / "project"
    models = project / "models"
    models.mkdir(parents=True)
    (project / "dbt_project.yml").write_text(
        "name: portia_desktop_proof\nversion: '1.0'\nconfig-version: 2\n"
        "profile: portia\nmodel-paths: [models]\n"
        "models:\n  portia_desktop_proof:\n    +materialized: table\n", encoding="utf-8"
    )
    (project / "profiles.yml").write_text(
        "portia:\n  target: local\n  outputs:\n    local:\n      type: duckdb\n"
        "      threads: 1\n      path: " + json.dumps(str(database)) + "\n", encoding="utf-8"
    )
    (models / "sales_total.sql").write_text(
        "select cast(coalesce(sum(amount), 0) as double) as total from main.sales", encoding="utf-8"
    )
    artifacts = directory / "artifacts"
    result = dbtRunner().invoke([
        "build", "--project-dir", str(project), "--profiles-dir", str(project),
        "--target-path", str(artifacts), "--log-path", str(directory / "logs"),
        "--no-use-colors", "--no-send-anonymous-usage-stats",
    ])
    if not result.success:
        raise RuntimeError(f"dbt build failed: {result.exception}")
    validate_materialization_artifacts(
        "sales_total",
        json.loads((artifacts / "manifest.json").read_text(encoding="utf-8")),
        json.loads((artifacts / "run_results.json").read_text(encoding="utf-8")),
    )


def main():
    import multiprocessing
    multiprocessing.freeze_support()
    parser = argparse.ArgumentParser()
    parser.add_argument("--request", type=Path, required=True)
    parser.add_argument("--watch-parent", action="store_true")
    arguments = parser.parse_args()
    if arguments.watch_parent:
        import os
        import sys
        import threading
        def watch_parent():
            # The engine holds the only write end. EOF also works on Windows and
            # after SIGKILL, unlike a best-effort shutdown RPC or PID polling.
            os.read(sys.stdin.fileno(), 1)
            os._exit(125)
        threading.Thread(target=watch_parent, daemon=True).start()
        arguments.request.parent.joinpath("runtime.pid").write_text(str(os.getpid()), encoding="ascii")
    run(arguments.request)


if __name__ == "__main__":
    main()
