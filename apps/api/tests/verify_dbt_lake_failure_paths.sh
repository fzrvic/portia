#!/usr/bin/env bash
# Compose integration: dbt failure paths preserve the last published Lake table.
# It creates a temporary PostgreSQL trigger only for the compensation test.
set -euo pipefail

API_URL="${API_URL:-http://localhost:4000}"
POLL_SECONDS="${POLL_SECONDS:-1}"
POLL_ATTEMPTS="${POLL_ATTEMPTS:-180}"
trigger_name=""
timeout_runner_recreated=0

require() { command -v "$1" >/dev/null || { echo "Missing required command: $1" >&2; exit 1; }; }
for command in curl jq docker; do require "$command"; done

get_json() { curl -fsS "$1"; }
post_json() { curl -fsS -X POST "$1" -H 'Content-Type: application/json' -d "$2"; }
patch_json() { curl -fsS -X PATCH "$1" -H 'Content-Type: application/json' -d "$2"; }

wait_for_status() {
  local url="$1" expected="$2" body status
  for ((attempt = 1; attempt <= POLL_ATTEMPTS; attempt++)); do
    body="$(get_json "$url")"
    status="$(jq -r '.status' <<<"$body")"
    if [[ "$status" == "$expected" ]]; then
      printf '%s\n' "$body"
      return 0
    fi
    if [[ "$status" =~ ^(COMPLETED|FAILED|CANCELLED)$ ]]; then
      echo "Expected $expected at $url, got $status: $(jq -r '.error_message // "no error message"' <<<"$body")" >&2
      return 1
    fi
    sleep "$POLL_SECONDS"
  done
  echo "Timed out waiting for $expected at $url" >&2
  return 1
}

wait_active() {
  local url="$1" status
  for ((attempt = 1; attempt <= POLL_ATTEMPTS; attempt++)); do
    status="$(get_json "$url" | jq -r '.status')"
    [[ "$status" == "QUEUED" || "$status" == "RUNNING" ]] && return 0
    [[ "$status" =~ ^(COMPLETED|FAILED|CANCELLED)$ ]] && { echo "Run ended before cancellation: $status" >&2; return 1; }
    sleep "$POLL_SECONDS"
  done
  return 1
}

run_environment_query() {
  local workspace_id="$1" environment_id="$2" lake_name="$3" expected="$4" execution execution_id result
  execution="$(post_json "$API_URL/api/workspaces/$workspace_id/environments/$environment_id/query" \
    "$(jq -nc --arg sql "select id from $lake_name" '{sql_text:$sql,purpose:"EDITOR"}')")"
  execution_id="$(jq -er '.id' <<<"$execution")"
  wait_for_status "$API_URL/api/workspaces/$workspace_id/executions/$execution_id" COMPLETED >/dev/null
  result="$(get_json "$API_URL/api/workspaces/$workspace_id/executions/$execution_id/result")"
  jq -e --argjson expected "$expected" '.rows == [[$expected]]' <<<"$result" >/dev/null
}

assert_published_value() {
  local expected="$1" environment_id
  for provider in DUCKDB SQLITE; do
    environment_id="$(jq -er --arg provider "$provider" '.[] | select(.provider_type == $provider) | .id' <<<"$environments")"
    run_environment_query "$workspace_id" "$environment_id" "$lake_name" "$expected"
  done
}

pg_sql() {
  docker compose exec -T postgres sh -c 'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "$1"' psql "$1"
}

assert_ducklake_value() {
  docker compose exec -T -e LEARNSQL_TEST_WORKSPACE_ID="$workspace_id" -e LEARNSQL_TEST_LAKE_NAME="$lake_name" dbt-runner \
    python -c 'import os, duckdb; from pathlib import Path; c=duckdb.connect(); endpoint=os.environ["S3_ENDPOINT"].removeprefix("http://").removeprefix("https://"); q=lambda value: chr(39)+value.replace(chr(39), chr(39)+chr(39))+chr(39); c.execute("INSTALL httpfs; LOAD httpfs; INSTALL ducklake; LOAD ducklake"); c.execute("SET s3_endpoint = "+q(endpoint)); c.execute("SET s3_url_style = "+q("path")); c.execute("SET s3_access_key_id = "+q(os.environ["S3_ACCESS_KEY_ID"])); c.execute("SET s3_secret_access_key = "+q(os.environ["S3_SECRET_ACCESS_KEY"])); c.execute("SET s3_use_ssl = false") if os.environ["S3_ENDPOINT"].startswith("http://") else None; workspace=os.environ["LEARNSQL_TEST_WORKSPACE_ID"]; catalog=Path("/app/data/env_storage/repository/lake") / workspace / "catalog.duckdb"; data="s3://"+os.environ["S3_BUCKET"]+"/lake/"+workspace+"/data"; c.execute("ATTACH "+q("ducklake:"+str(catalog))+" AS lake (DATA_PATH "+q(data)+")"); name=os.environ["LEARNSQL_TEST_LAKE_NAME"].replace(chr(34), chr(34)+chr(34)); rows=c.execute("SELECT id FROM lake.main.\""+name+"\"").fetchall(); assert rows == [(1,)], rows'
}

cleanup() {
  if [[ -n "$trigger_name" ]]; then
    pg_sql "DROP TRIGGER IF EXISTS $trigger_name ON lake_table_origins; DROP FUNCTION IF EXISTS ${trigger_name}_fn();" >/dev/null || true
  fi
  if (( timeout_runner_recreated )); then
    docker compose up -d --force-recreate dbt-runner >/dev/null || true
  fi
}
trap cleanup EXIT

get_json "$API_URL/api/workspaces" >/dev/null
workspace_id="$(get_json "$API_URL/api/workspaces" | jq -er '.[0].id')"
suffix="$(date +%s)"
project_name="dbt_failure_$suffix"
model_name="orders_failure_$suffix"
lake_name="lake_failure_$suffix"
base_payload() {
  jq -nc --arg name "$model_name" --arg path "models/$model_name.sql" --arg lake "$lake_name" --arg sql "$1" --argjson tests "$2" \
    '{name:$name,path:$path,lake_table_name:$lake,sql:$sql,tests:$tests}'
}

echo "Creating baseline dbt Lake table"
project="$(post_json "$API_URL/api/workspaces/$workspace_id/dbt/projects" "$(jq -nc --arg name "$project_name" '{name:$name,description:"dbt failure-path test"}')")"
project_id="$(jq -er '.id' <<<"$project")"
model="$(post_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models" "$(base_payload 'select 1::integer as id' '[{"type":"not_null","column":"id"}]')")"
model_id="$(jq -er '.id' <<<"$model")"
run="$(post_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models/$model_id/materializations" '{}')"
wait_for_status "$API_URL/api/workspaces/$workspace_id/dbt/materializations/$(jq -er '.id' <<<"$run")" COMPLETED >/dev/null
lake_table_id="$(get_json "$API_URL/api/workspaces/$workspace_id/lake/tables" | jq -er --arg name "$lake_name" '.[] | select(.name == $name) | .id')"
dataset="$(post_json "$API_URL/api/workspaces/$workspace_id/datasets" "$(jq -nc --arg name "Failure dataset $suffix" --arg table "$lake_table_id" '{name:$name,description:"dbt failure-path test",lake_table_ids:[$table]}')")"
wait_for_status "$API_URL/api/workspaces/$workspace_id/dataset-jobs/$(jq -er '.id' <<<"$dataset")" COMPLETED >/dev/null
environments="$(get_json "$API_URL/api/workspaces/$workspace_id/environments")"
assert_published_value 1

echo "Verifying failed dbt tests do not publish a new Lake table"
patch_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models/$model_id" "$(base_payload 'select 2::integer as id' '[{"type":"accepted_values","column":"id","values":["1"]}]')" >/dev/null
run="$(post_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models/$model_id/materializations" '{}')"
wait_for_status "$API_URL/api/workspaces/$workspace_id/dbt/materializations/$(jq -er '.id' <<<"$run")" FAILED >/dev/null
assert_published_value 1

echo "Verifying runner timeout does not publish a new Lake table"
DBT_RUN_TIMEOUT_SECONDS=1 docker compose up -d --force-recreate dbt-runner >/dev/null
timeout_runner_recreated=1
patch_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models/$model_id" "$(base_payload 'select * from range(1000000000000) as t(id)' '[{"type":"not_null","column":"id"}]')" >/dev/null
run="$(post_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models/$model_id/materializations" '{}')"
wait_for_status "$API_URL/api/workspaces/$workspace_id/dbt/materializations/$(jq -er '.id' <<<"$run")" FAILED >/dev/null
assert_published_value 1
docker compose up -d --force-recreate dbt-runner >/dev/null
timeout_runner_recreated=0

echo "Verifying cancellation preserves the published Lake table"
run="$(post_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models/$model_id/materializations" '{}')"
run_id="$(jq -er '.id' <<<"$run")"
run_url="$API_URL/api/workspaces/$workspace_id/dbt/materializations/$run_id"
wait_active "$run_url"
post_json "$run_url/cancel" '{}' >/dev/null
wait_for_status "$run_url" CANCELLED >/dev/null
assert_published_value 1

echo "Verifying registration failure rolls DuckLake promotion back"
patch_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models/$model_id" "$(base_payload 'select 2::integer as id' '[{"type":"not_null","column":"id"}]')" >/dev/null
trigger_name="fail_dbt_registration_$suffix"
pg_sql "CREATE FUNCTION ${trigger_name}_fn() RETURNS trigger LANGUAGE plpgsql AS \$\$ BEGIN RAISE EXCEPTION 'forced dbt registration failure'; END; \$\$; CREATE TRIGGER $trigger_name BEFORE INSERT OR UPDATE ON lake_table_origins FOR EACH ROW EXECUTE FUNCTION ${trigger_name}_fn();" >/dev/null
run="$(post_json "$API_URL/api/workspaces/$workspace_id/dbt/projects/$project_id/models/$model_id/materializations" '{}')"
wait_for_status "$API_URL/api/workspaces/$workspace_id/dbt/materializations/$(jq -er '.id' <<<"$run")" FAILED >/dev/null
pg_sql "DROP TRIGGER $trigger_name ON lake_table_origins; DROP FUNCTION ${trigger_name}_fn();" >/dev/null
trigger_name=""
assert_ducklake_value
assert_published_value 1

echo "dbt Lake failure-path Compose test passed"
