#!/usr/bin/env bash
# Compose integration: dbt model -> immutable revision -> DuckDB -> DuckLake ->
# outbox-driven DuckDB/SQLite environment refresh.
set -euo pipefail

API_URL="${API_URL:-http://localhost:4000}"
POLL_SECONDS="${POLL_SECONDS:-1}"
POLL_ATTEMPTS="${POLL_ATTEMPTS:-180}"

require() { command -v "$1" >/dev/null || { echo "Missing required command: $1" >&2; exit 1; }; }
for command in curl jq; do require "$command"; done

get_json() { curl -fsS "$1"; }
post_json() { curl -fsS -X POST "$1" -H 'Content-Type: application/json' -d "$2"; }
patch_json() { curl -fsS -X PATCH "$1" -H 'Content-Type: application/json' -d "$2"; }

wait_completed() {
  local url="$1" body status
  for ((attempt = 1; attempt <= POLL_ATTEMPTS; attempt++)); do
    body="$(get_json "$url")"
    status="$(jq -r '.status' <<<"$body")"
    case "$status" in
      COMPLETED) printf '%s\n' "$body"; return 0 ;;
      FAILED|CANCELLED)
        echo "Job at $url ended $status: $(jq -r '.error_message // "no error message"' <<<"$body")" >&2
        return 1 ;;
    esac
    sleep "$POLL_SECONDS"
  done
  echo "Timed out waiting for $url" >&2
  return 1
}

run_environment_query() {
  local workspace_id="$1" environment_id="$2" lake_name="$3" execution execution_id result
  execution="$(post_json "$API_URL/api/workspaces/$workspace_id/environments/$environment_id/query" \
    "$(jq -nc --arg sql "select id from $lake_name" '{sql_text:$sql,purpose:"EDITOR"}')")"
  execution_id="$(jq -er '.id' <<<"$execution")"
  wait_completed "$API_URL/api/workspaces/$workspace_id/executions/$execution_id" >/dev/null
  result="$(get_json "$API_URL/api/workspaces/$workspace_id/executions/$execution_id/result")"
  jq -e '.rows == [[2]]' <<<"$result" >/dev/null
}

get_json "$API_URL/api/workspaces" >/dev/null
workspace_id="$(get_json "$API_URL/api/workspaces" | jq -er '.[0].id')"
suffix="$(date +%s)"
project_name="dbt_e2e_$suffix"
model_name="orders_e2e_$suffix"
lake_name="lake_e2e_$suffix"

echo "Creating dbt project and first immutable revision"
project="$(post_json "$API_URL/api/workspaces/$workspace_id/dbt/projects" \
  "$(jq -nc --arg name "$project_name" '{name:$name,description:"dbt Lake e2e"}')")"
project_id="$(jq -er '.id' <<<"$project")"
model_payload="$(jq -nc --arg name "$model_name" --arg path "models/$model_name.sql" --arg lake "$lake_name" \
  --arg sql 'select 1::integer as id' '{name:$name,path:$path,lake_table_name:$lake,sql:$sql,tests:[{type:"not_null",column:"id"}]}')"
model="$(post_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models" "$model_payload")"
model_id="$(jq -er '.id' <<<"$model")"
first_run="$(post_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models/$model_id/materializations" '{}')"
first_run_id="$(jq -er '.id' <<<"$first_run")"
wait_completed "$API_URL/api/workspaces/$workspace_id/dbt/materializations/$first_run_id" >/dev/null

lake_table_id="$(get_json "$API_URL/api/workspaces/$workspace_id/lake/tables" | jq -er --arg name "$lake_name" '.[] | select(.name == $name) | .id')"
echo "Creating a dataset so the next dbt materialization must refresh environments"
dataset="$(post_json "$API_URL/api/workspaces/$workspace_id/datasets" \
  "$(jq -nc --arg name "Dataset e2e $suffix" --arg table "$lake_table_id" '{name:$name,description:"dbt e2e",lake_table_ids:[$table]}')")"
dataset_job_id="$(jq -er '.id' <<<"$dataset")"
wait_completed "$API_URL/api/workspaces/$workspace_id/dataset-jobs/$dataset_job_id" >/dev/null

echo "Publishing the second revision and waiting for the outbox refresh"
updated_payload="$(jq -nc --arg name "$model_name" --arg path "models/$model_name.sql" --arg lake "$lake_name" \
  --arg sql 'select 2::integer as id' '{name:$name,path:$path,lake_table_name:$lake,sql:$sql,tests:[{type:"not_null",column:"id"}]}')"
patch_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models/$model_id" "$updated_payload" >/dev/null
second_run="$(post_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models/$model_id/materializations" '{}')"
second_run_id="$(jq -er '.id' <<<"$second_run")"
wait_completed "$API_URL/api/workspaces/$workspace_id/dbt/materializations/$second_run_id" >/dev/null

environments="$(get_json "$API_URL/api/workspaces/$workspace_id/environments")"
for provider in DUCKDB SQLITE; do
  environment_id="$(jq -er --arg provider "$provider" '.[] | select(.provider_type == $provider) | .id' <<<"$environments")"
  for ((attempt = 1; attempt <= POLL_ATTEMPTS; attempt++)); do
    if get_json "$API_URL/api/workspaces/$workspace_id/lake/refresh-state" | jq -e --arg environment "$environment_id" \
      '.[] | select(.environment_id == $environment and .applied_lake_revision != null)' >/dev/null; then
      break
    fi
    sleep "$POLL_SECONDS"
  done
  run_environment_query "$workspace_id" "$environment_id" "$lake_name"
done

echo "dbt Lake e2e passed: revisions materialized and both environments refreshed"
