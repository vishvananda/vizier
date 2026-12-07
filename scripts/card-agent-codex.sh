#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 ]]; then
  printf '%s\n' 'usage: card-agent-codex.sh JOB_JSON RESULT_JSON' >&2
  exit 2
fi

job_json=$1
result_json=$2
script_dir=$(cd "$(dirname "$0")" && pwd)
prompt_path=${VIZIER_CARD_AGENT_PROMPT_PATH:-}
thread_path=${VIZIER_CARD_AGENT_THREAD_PATH:-}
goal_status_path=${VIZIER_CARD_AGENT_GOAL_STATUS_PATH:-}
model=${VIZIER_CARD_AGENT_MODEL:-gpt-6-luna}
reasoning=${VIZIER_CARD_AGENT_REASONING_EFFORT:-max}
sandbox=${VIZIER_CARD_AGENT_SANDBOX:-workspace-write}
goal_file=${VIZIER_CARD_AGENT_GOAL_FILE:-$script_dir/card-agent-goal-v1.txt}

if [[ ! -f $job_json || ! -f $prompt_path ]]; then
  printf '%s\n' 'card job and rendered prompt are required' >&2
  exit 2
fi
if [[ -z $thread_path || -z $goal_status_path ]]; then
  printf '%s\n' 'card thread and goal status paths are required' >&2
  exit 2
fi

probe_args=()
if [[ $sandbox == workspace-write ]]; then
  probe_args+=(--check-target)
fi
python3 "$script_dir/card_agent_sandbox.py" preflight --cwd "$PWD" --mode "$sandbox" "${probe_args[@]}"
tool_path=$(python3 "$script_dir/card_agent_sandbox.py" path)
tool_environment=$(python3 "$script_dir/card_agent_sandbox.py" config)

thread_args=(--cwd "$PWD" --model "$model" --reasoning-effort "$reasoning"
  --tool-path "$tool_path" --goal-file "$goal_file" --output "$thread_path")

# The gateway backend is the same Codex harness pointed at an OpenAI-compatible
# provider. --ignore-user-config discards any config.toml that would name that
# provider, so the trusted wrapper passes it explicitly, and the run reads
# sessions from the operator's own CODEX_HOME. Both come from the environment,
# never from the job; the job names only the backend it was assigned.
backend=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["runtime"]["backend"])' "$job_json")
gateway_args=()
if [[ $backend == openrouter ]]; then
  export CODEX_HOME=${VIZIER_CARD_AGENT_GATEWAY_HOME:?gateway backend requires a Codex home}
  while IFS= read -r argument; do gateway_args+=("$argument"); done < <(
    python3 -c 'import sys; sys.path.insert(0, sys.argv[1]); import card_agent_backend as backend; print("\n".join(backend.gateway_arguments()))' "$script_dir"
  )
fi
# A draft continuation forks the parent attempt's thread when this host still
# has it, keeping that conversation; otherwise it starts fresh as before.
parent=${VIZIER_CARD_AGENT_PARENT_ATTEMPT:-}
fork_thread='' prior_cwd=''
if [[ -n $parent ]]; then
  IFS=$'\t' read -r fork_thread prior_cwd < <(python3 "$script_dir/card_agent_session_fork.py" codex-thread "$parent" "$job_json" || true) || true
fi
if [[ -n $fork_thread ]] && node "$script_dir/frontend-edit-codex-goal.mjs" fork --from-thread "$fork_thread" "${thread_args[@]}"; then
  printf '{"event": "session-fork", "parent": "%s", "from": "%s"}\n' "$parent" "$fork_thread"
else
  if [[ -n $parent ]]; then
    printf '{"event": "session-fork-unavailable", "parent": "%s"}\n' "$parent"
  fi
  fork_thread=''
  node "$script_dir/frontend-edit-codex-goal.mjs" create "${thread_args[@]}"
fi
thread_id=$(node -e 'const fs=require("node:fs");const v=JSON.parse(fs.readFileSync(process.argv[1],"utf8"));if(typeof v.thread_id!=="string")process.exit(1);process.stdout.write(v.thread_id)' "$thread_path")

wait_config=$(python3 -c 'import sys; sys.path.insert(0, sys.argv[1]); import card_agent_backend as backend; print(backend.CODEX_WAIT_CONFIG)' "$script_dir")
agent_exit=0
{
  python3 -c 'import sys; sys.path.insert(0, sys.argv[1]); import card_agent_backend as backend; print(backend.CODEX_WAIT_GUIDANCE)' "$script_dir"
  if [[ -n $fork_thread ]]; then
    python3 "$script_dir/card_agent_session_fork.py" note "$prior_cwd" "$PWD"
  fi
  command cat "$prompt_path"
} | codex exec \
  --model "$model" \
  --sandbox "$sandbox" \
  --skip-git-repo-check \
  --ignore-user-config \
  ${gateway_args[@]+"${gateway_args[@]}"} \
  --config features.goals=true \
  --config "$wait_config" \
  --config "model_reasoning_effort=$reasoning" \
  --config sandbox_workspace_write.network_access=false \
  --config shell_environment_policy.inherit=none \
  --config "$tool_environment" \
  --output-last-message "$result_json" \
  --color never \
  resume "$thread_id" - || agent_exit=$?

node "$script_dir/frontend-edit-codex-goal.mjs" get \
  --cwd "$PWD" \
  --thread "$thread_id" \
  --output "$goal_status_path"
if [[ $agent_exit -ne 0 ]]; then
  exit "$agent_exit"
fi
node -e '
const fs=require("node:fs");
const goal=JSON.parse(fs.readFileSync(process.argv[1],"utf8"));
let result;
try {
  result=JSON.parse(fs.readFileSync(process.argv[2],"utf8"));
} catch {
  process.exit(0);
}
const terminalClassification=result.decision==="needs_foundation"||result.decision==="needs_review"||result.decision==="needs-review"||result.decision==="semantic-conflict"||result.decision==="refused";
if(goal.goal?.status!=="complete"&&!terminalClassification){
  // A Codex goal is marked by the model itself, so an unmarked one proves nothing either way. The runner
  // refuses a completed result whose check, gates and audit did not pass on the final tree; that is the
  // judge. Failing here threw away nine finished attempts through 2026-09-21 (ice-cap-8c1339c3 had passed
  // everything and only forgot the mark).
  console.error(`note: completed card result left goal ${goal.goal?.status??"missing"}; the runner verifies the exit criteria`);
}
' "$goal_status_path" "$result_json"
