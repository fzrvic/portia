import json
import re
from uuid import UUID


def parse_uuid(value: str) -> UUID:
    return UUID(str(value))


def validate_model_name(value: str) -> str:
    value = value.strip()
    if not re.fullmatch(r"[A-Za-z0-9_]{1,255}", value):
        raise ValueError("model_name must contain only letters, numbers, and underscores")
    return value


def redact_error(text: str) -> str:
    text = re.sub(
        r"(?i)\b(password|secret|token|api[_-]?key|access[_-]?key)\b\s*[:=]\s*[^\s,;]+",
        r"\1=[REDACTED]",
        text,
    )
    return re.sub(r"(?i)(://[^\s:/]+:)[^@\s]+@", r"\1[REDACTED]@", text)


def dbt_failure_detail(stdout: str, stderr: str) -> str:
    """Return a bounded, redacted dbt failure message.

    dbt emits normal build failures to stdout, so stderr alone can be empty.
    Keeping both streams makes the runner's 422 response actionable without
    exposing credentials.
    """
    output = f"stdout:\n{stdout}\nstderr:\n{stderr}".strip()
    return redact_error(output[-4000:])


def render_lake_sources(table_names) -> str:
    """Render platform-owned sources for tables staged in DuckDB's main schema."""
    tables = sorted({name for name in table_names if name})
    # The logical dbt source name intentionally differs from the physical
    # schema. `_stage_lake_inputs` creates the per-run input tables in `main`.
    lines = ["version: 2", "sources:", "  - name: portia_lake", "    schema: main", "    tables:"]
    if not tables:
        lines[-1] = "    tables: []"
    lines.extend(f"      - name: {json.dumps(name)}" for name in tables)
    return "\n".join(lines) + "\n"


def validate_test_definitions(definitions) -> list[dict]:
    """Validate the same small declarative test contract at the runner boundary."""
    if not isinstance(definitions, list) or len(definitions) > 100:
        raise ValueError("test_definitions must be a list with at most 100 entries")
    validated = []
    for definition in definitions:
        if not isinstance(definition, dict):
            raise ValueError("each test definition must be an object")
        kind, column, values = definition.get("type"), definition.get("column"), definition.get("values")
        if kind not in {"not_null", "unique", "accepted_values"}:
            raise ValueError("test type must be not_null, unique, or accepted_values")
        if not isinstance(column, str) or not re.fullmatch(r"[A-Za-z0-9_]{1,255}", column):
            raise ValueError("test column must contain only letters, numbers, and underscores")
        if kind == "accepted_values":
            if not isinstance(values, list) or not 1 <= len(values) <= 1000 or any(
                not isinstance(value, str) or not 1 <= len(value.strip()) <= 255 for value in values
            ):
                raise ValueError("accepted_values requires between 1 and 1000 non-empty values")
            validated.append({"type": kind, "column": column, "values": [value.strip() for value in values]})
        elif values is not None:
            raise ValueError(f"{kind} tests do not accept values")
        else:
            validated.append({"type": kind, "column": column})
    return validated


def render_model_tests(model_name: str, definitions) -> str:
    """Render controlled generic dbt tests into a platform-owned schema file."""
    definitions = validate_test_definitions(definitions)
    lines = ["version: 2", "models:", f"  - name: {json.dumps(validate_model_name(model_name))}", "    columns:"]
    if not definitions:
        lines[-1] = "    columns: []"
    for definition in definitions:
        lines.extend([f"      - name: {json.dumps(definition['column'])}", "        tests:"])
        if definition["type"] == "accepted_values":
            lines.append("          - accepted_values:")
            lines.append("              values: " + json.dumps(definition["values"]))
        else:
            lines.append(f"          - {definition['type']}")
    return "\n".join(lines) + "\n"


def validate_materialization_artifacts(model_name: str, manifest, run_results) -> str:
    """Require dbt artifacts to prove the requested platform model was built."""
    expected_name = validate_model_name(model_name)
    nodes = manifest.get("nodes") if isinstance(manifest, dict) else None
    if not isinstance(nodes, dict):
        raise ValueError("dbt manifest has no nodes object")
    candidates = [
        node for node in nodes.values()
        if isinstance(node, dict)
        and node.get("resource_type") == "model"
        and node.get("name") == expected_name
        and str(node.get("original_file_path", "")).replace("\\", "/").startswith("models/")
    ]
    if len(candidates) != 1:
        raise ValueError("dbt manifest does not contain exactly one requested model")
    node = candidates[0]
    unique_id = node.get("unique_id")
    if not isinstance(unique_id, str):
        raise ValueError("requested dbt model has no unique identifier")
    results = run_results.get("results") if isinstance(run_results, dict) else None
    if not isinstance(results, list) or not any(
        isinstance(result, dict)
        and result.get("unique_id") == unique_id
        and result.get("status") == "success"
        for result in results
    ):
        raise ValueError("requested dbt model did not complete successfully")
    alias = node.get("alias", expected_name)
    if alias != expected_name:
        raise ValueError("dbt model alias must match the requested model name")
    return expected_name


def dbt_build_command(model_name: str) -> list[str]:
    """Build a model and its upstream graph before promoting the target."""
    return ["dbt", "build", "--select", "+" + validate_model_name(model_name)]
