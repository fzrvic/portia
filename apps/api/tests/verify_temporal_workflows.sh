#!/usr/bin/env bash
set -euo pipefail

API_URL="${API_URL:-http://localhost:4000}"
POLL_SECONDS="${POLL_SECONDS:-1}"
POLL_ATTEMPTS="${POLL_ATTEMPTS:-120}"

require() {
  command -v "$1" >/dev/null || { echo "Missing required command: $1" >&2; exit 1; }
}

poll_job() {
  local url="$1"
  local status=""
  local body=""
  for ((attempt = 1; attempt <= POLL_ATTEMPTS; attempt++)); do
    body="$(curl -fsS "$url")"
    status="$(jq -r '.status' <<<"$body")"
    case "$status" in
      COMPLETED) printf '%s\n' "$body"; return 0 ;;
      FAILED|CANCELLED)
        echo "Job ended as $status: $(jq -r '.error_message // "no error message"' <<<"$body")" >&2
        return 1
        ;;
    esac
    sleep "$POLL_SECONDS"
  done
  echo "Timed out waiting for $url (last status: $status)" >&2
  return 1
}

assert_temporal_workflow() {
  local workflow_id="$1"
  docker compose exec -T temporal temporal --address temporal:7233 workflow describe \
    --workflow-id "$workflow_id" >/dev/null
}

require curl
require jq
require docker

curl -fsS "${API_URL}/api/workspaces" >/dev/null
docker compose exec -T temporal temporal --address temporal:7233 operator cluster health >/dev/null

workspace_id="$(curl -fsS "${API_URL}/api/workspaces" | jq -er '.[0].id')"
environment_id="$(curl -fsS "${API_URL}/api/workspaces/${workspace_id}/environments" | jq -er '.[0].id')"
suffix="$(date +%s)"

echo "Query workflow"
query_job="$(curl -fsS -X POST "${API_URL}/api/workspaces/${workspace_id}/environments/${environment_id}/query" \
  -H 'Content-Type: application/json' \
  -d '{"sql_text":"SELECT 1 AS temporal_test","purpose":"EDITOR"}')"
query_id="$(jq -er '.id' <<<"$query_job")"
poll_job "${API_URL}/api/workspaces/${workspace_id}/executions/${query_id}" >/dev/null
assert_temporal_workflow "query-execution-${query_id}"

echo "Raw-to-Lake workflow"
fixture="$(mktemp -t learnsql-temporal-XXXXXX.csv)"
printf 'id,name\n1,temporal\n' >"$fixture"
raw_asset="$(curl -fsS -X POST "${API_URL}/api/workspaces/${workspace_id}/repository/raw" \
  -F "file=@${fixture};filename=temporal.csv;type=text/csv" -F "name=Temporal verification ${suffix}")"
rm -f "$fixture"
asset_id="$(jq -er '.id' <<<"$raw_asset")"
raw_file_id="$(curl -fsS "${API_URL}/api/workspaces/${workspace_id}/repository/raw/${asset_id}/files" | jq -er '.[0].id')"
table_name="temporal_verify_${suffix}"
lake_payload="$(jq -nc --arg file "$raw_file_id" --arg name "$table_name" \
  '{raw_file_ids:[$file],table_names:{($file):$name}}')"
lake_job="$(curl -fsS -X POST "${API_URL}/api/workspaces/${workspace_id}/repository/lake/imports" \
  -H 'Content-Type: application/json' -d "$lake_payload")"
lake_job_id="$(jq -er '.id' <<<"$lake_job")"
lake_done="$(poll_job "${API_URL}/api/workspaces/${workspace_id}/repository/lake/imports/${lake_job_id}")"
lake_table_id="$(jq -er '.created_table_ids[0]' <<<"$lake_done")"
assert_temporal_workflow "lake-import-${lake_job_id}"

echo "Warehouse workflow"
dataset_payload="$(jq -nc --arg name "Temporal verification ${suffix}" --arg table "$lake_table_id" \
  '{name:$name,description:"Temporal workflow smoke test",lake_table_ids:[$table]}')"
dataset="$(curl -fsS -X POST "${API_URL}/api/workspaces/${workspace_id}/repository/warehouse/datasets" \
  -H 'Content-Type: application/json' -d "$dataset_payload")"
dataset_id="$(jq -er '.id' <<<"$dataset")"
warehouse_job="$(curl -fsS -X POST "${API_URL}/api/workspaces/${workspace_id}/environments/${environment_id}/warehouse-datasets/${dataset_id}/load")"
warehouse_job_id="$(jq -er '.id' <<<"$warehouse_job")"
poll_job "${API_URL}/api/workspaces/${workspace_id}/environments/${environment_id}/warehouse-load-jobs/${warehouse_job_id}" >/dev/null
assert_temporal_workflow "warehouse-load-${warehouse_job_id}"

if [[ -n "${KAGGLE_DATASET_REF:-}" && -n "${KAGGLE_FILE_NAME:-}" ]]; then
  echo "Kaggle workflow"
  kaggle_payload="$(jq -nc --arg ref "$KAGGLE_DATASET_REF" --arg file "$KAGGLE_FILE_NAME" \
    --arg name "Temporal Kaggle verification ${suffix}" \
    '{dataset_ref:$ref,file_name:$file,name:$name,terms_acknowledged:true}')"
  kaggle_job="$(curl -fsS -X POST "${API_URL}/api/workspaces/${workspace_id}/datasets/kaggle/import-jobs" \
    -H 'Content-Type: application/json' -d "$kaggle_payload")"
  kaggle_job_id="$(jq -er '.id' <<<"$kaggle_job")"
  poll_job "${API_URL}/api/workspaces/${workspace_id}/datasets/kaggle/import-jobs/${kaggle_job_id}" >/dev/null
  assert_temporal_workflow "kaggle-import-${kaggle_job_id}"
else
  echo "Kaggle workflow skipped: set KAGGLE_DATASET_REF and KAGGLE_FILE_NAME to test a licensed source"
fi

echo "Temporal workflow verification passed"
