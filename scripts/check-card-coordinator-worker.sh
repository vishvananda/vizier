#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
worker_root="$repo_root/workers/card-coordinator"
config="$worker_root/wrangler.local.jsonc"
fixture_dir="$repo_root/target/card-coordinator"
port="${VIZIER_CARD_COORDINATOR_CHECK_PORT:-18804}"
sync_token="local-card-queue-sync-token-v1"
operator_token="local-card-queue-operator-token-v1"
persist_dir=""
worker_pid=""

cleanup() {
  if [[ -n "$worker_pid" ]] && kill -0 "$worker_pid" 2>/dev/null; then
    kill "$worker_pid"
    wait "$worker_pid" 2>/dev/null || true
  fi
  if [[ -n "$persist_dir" && -d "$persist_dir" ]]; then
    rm -rf -- "$persist_dir"
  fi
}
trap cleanup EXIT

"$repo_root/scripts/check-tools.sh" workers
# The Worker's own pinned TypeScript; reinstall only when its lockfile changes.
installed_lock="$worker_root/node_modules/.vizier-package-lock.json"
if [[ ! -x "$worker_root/node_modules/.bin/tsc" ]] || ! cmp -s "$worker_root/package-lock.json" "$installed_lock"; then
  npm ci --prefix "$worker_root" --no-audit --no-fund >/dev/null
  cp "$worker_root/package-lock.json" "$installed_lock"
fi
mkdir -p "$fixture_dir"
wrangler types "$fixture_dir/worker-types.d.ts" --config "$config" \
  --include-runtime=true --include-env=true >/dev/null
"$worker_root/node_modules/.bin/tsc" --noEmit --strict --skipLibCheck \
  --target es2022 --module esnext --moduleResolution bundler --lib es2022,webworker \
  "$fixture_dir/worker-types.d.ts" "$worker_root/src/index.ts"
wrangler deploy --dry-run --config "$config" --outdir "$fixture_dir/bundle" >/dev/null

persist_dir="$(mktemp -d "$fixture_dir/state.XXXXXX")"
CI=1 wrangler d1 migrations apply QUEUE_DB --local --config "$config" \
  --persist-to "$persist_dir" >/dev/null
wrangler dev --local --config "$config" --persist-to "$persist_dir" \
  --ip 127.0.0.1 --port "$port" --log-level error \
  >"$fixture_dir/wrangler.log" 2>&1 &
worker_pid=$!

ready=""
for _ in {1..100}; do
  if curl --silent --fail --header "authorization: Bearer $sync_token" \
    "http://127.0.0.1:$port/health" >/dev/null 2>&1; then
    ready=1
    break
  fi
  sleep 0.1
done
if [[ -z "$ready" ]]; then
  printf 'card coordinator Worker did not start\n' >&2
  sed -n '1,160p' "$fixture_dir/wrangler.log" >&2
  exit 1
fi

unauthorized="$(curl --silent --output /dev/null --write-out '%{http_code}' \
  "http://127.0.0.1:$port/v1/status")"
[[ "$unauthorized" == "404" ]]

jq -cn '{
  schema_version: 1,
  coordinator_id: "coordinator-test",
  source_head_event_id: 9,
  source_observed_at: "2026-09-04T12:00:00+00:00",
  events: [
    {
      idempotency_key: "coordinator-test:5",
      coordinator_id: "coordinator-test",
      source_event_id: 5,
      entity_type: "set",
      entity_id: "DRK",
      event_type: "inventory-imported",
      payload: {total_cards: 119},
      snapshot: {
        id: "DRK", status: "active", total_cards: 119,
        implemented_cards: 22, updated_at: "2026-09-04T11:59:00+00:00"
      },
      source_created_at: "2026-09-04T11:59:00+00:00"
    },
    {
      idempotency_key: "coordinator-test:6",
      coordinator_id: "coordinator-test",
      source_event_id: 6,
      entity_type: "job",
      entity_id: "drk-failed-card",
      event_type: "job-failed",
      payload: {reason: "fixture"},
      snapshot: {
        id: "drk-failed-card", status: "verification-failed",
        updated_at: "2026-09-04T12:00:00+00:00"
      },
      source_created_at: "2026-09-04T12:00:00+00:00"
    },
    {
      idempotency_key: "coordinator-test:7",
      coordinator_id: "coordinator-test",
      source_event_id: 7,
      entity_type: "workflow-review",
      entity_id: "review-atq-arn",
      event_type: "dark-rebase-analyzed",
      payload: {rebased_commit: "dddddddddddddddddddddddddddddddddddddddd"},
      snapshot: {
        id: "review-atq-arn", status: "reviewed",
        end_commit: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        rebased_commit: "dddddddddddddddddddddddddddddddddddddddd",
        updated_at: "2026-09-04T12:00:00+00:00"
      },
      source_created_at: "2026-09-04T12:00:00+00:00"
    },
    {
      idempotency_key: "coordinator-test:8",
      coordinator_id: "coordinator-test",
      source_event_id: 8,
      entity_type: "canary",
      entity_id: "canary-1",
      event_type: "canary-baseline-compared",
      payload: {status: "passed"},
      snapshot: {
        id: "canary-1", status: "ready-for-publication",
        target_epochs: 2, completed_epochs: 2, comparison_status: "passed",
        updated_at: "2026-09-04T12:00:00+00:00"
      },
      source_created_at: "2026-09-04T12:00:00+00:00"
    }
  ]
}' >"$fixture_dir/events.json"
for _ in 1 2; do
  curl --silent --show-error --fail-with-body --request POST \
    --header "authorization: Bearer $sync_token" \
    --header 'content-type: application/json' \
    --data-binary "@$fixture_dir/events.json" \
    "http://127.0.0.1:$port/v1/sync/events" >/dev/null
done

curl --silent --show-error --fail-with-body \
  --header "authorization: Bearer $operator_token" \
  "http://127.0.0.1:$port/v1/status" >"$fixture_dir/status.json"
jq --exit-status '
  .cursors == [{
    coordinator_id: "coordinator-test",
    source_head_event_id: 9,
    last_applied_event_id: 8,
    source_observed_at: "2026-09-04T12:00:00+00:00",
    projected_at: .cursors[0].projected_at
  }]
  and ([.entities[] | select(.entity_type == "set" and .entity_id == "DRK")] | length) == 1
  and ([.entities[] | select(.entity_type == "workflow-review" and .summary.rebased_commit == "dddddddddddddddddddddddddddddddddddddddd")] | length) == 1
  and ([.entities[] | select(.entity_type == "canary" and .status == "ready-for-publication" and .summary.comparison_status == "passed")] | length) == 1
  and ([.failures[] | select(.entity_id == "drk-failed-card")] | length) == 1
' "$fixture_dir/status.json" >/dev/null

request_origin="http://127.0.0.1:$port"
jq -cn '{
  idempotency_key: "operator-fixture-pause-001",
  action: "pause", target_type: "queue", target_id: "global",
  payload: {reason: "fixture review"}, actor: "worker-check"
}' >"$fixture_dir/request.json"
for copy in first duplicate; do
  curl --silent --show-error --fail-with-body --request POST \
    --header "authorization: Bearer $operator_token" \
    --header "origin: $request_origin" \
    --header 'content-type: application/json' \
    --data-binary "@$fixture_dir/request.json" \
    "http://127.0.0.1:$port/v1/requests" >"$fixture_dir/request-$copy.json"
done
jq --exit-status --slurp '.[0].id == .[1].id and .[0].status == "pending"' \
  "$fixture_dir/request-first.json" "$fixture_dir/request-duplicate.json" >/dev/null

curl --silent --show-error --fail-with-body \
  --header "authorization: Bearer $sync_token" \
  "http://127.0.0.1:$port/v1/sync/requests" >"$fixture_dir/inbox.json"
jq --exit-status '.requests | length == 1 and .[0].action == "pause"' \
  "$fixture_dir/inbox.json" >/dev/null
request_id="$(jq -r '.requests[0].id' "$fixture_dir/inbox.json")"
jq -cn '{status: "applied", result: {leasing_paused: true}}' \
  | curl --silent --show-error --fail-with-body --request POST \
      --header "authorization: Bearer $sync_token" \
      --header 'content-type: application/json' --data-binary @- \
      "http://127.0.0.1:$port/v1/sync/requests/$request_id/imported" >/dev/null
curl --silent --show-error --fail-with-body \
  --header "authorization: Bearer $sync_token" \
  "http://127.0.0.1:$port/v1/sync/requests" >"$fixture_dir/empty-inbox.json"
jq --exit-status '.requests == []' "$fixture_dir/empty-inbox.json" >/dev/null

curl --silent --show-error --fail-with-body \
  --header "authorization: Bearer $operator_token" \
  "http://127.0.0.1:$port/" >"$fixture_dir/operator.html"
grep -Fq 'Card queue' "$fixture_dir/operator.html"
grep -Fq 'data-filter="workflow-review">Reviews' "$fixture_dir/operator.html"
grep -Fq 'data-filter="canary">Canaries' "$fixture_dir/operator.html"

CI=1 wrangler d1 execute QUEUE_DB --local --config "$config" \
  --persist-to "$persist_dir" --json \
  --command "SELECT COUNT(*) AS count FROM projection_event" \
  >"$fixture_dir/event-count.json"
jq --exit-status '.[0].results == [{count: 4}]' "$fixture_dir/event-count.json" >/dev/null

printf 'Card coordinator Worker checks pass\n'
