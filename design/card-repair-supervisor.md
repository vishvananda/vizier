# Persistent pipeline repair supervisor

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Progress: implemented; local trusted-operator canary.

The local dispatcher polls Ralph through a bounded, read-only SQL probe every
20 seconds. It runs outside the card coordinator and stores incidents, attempts,
the Codex thread ID and token usage in a separate SQLite database. It does not
change the coordinator schema or consume a card-worker slot.

## Execution and authority

One Astra/low thread handles workflow failures in a dedicated worktree. The
dispatcher resumes that exact thread with `codex exec resume`; it does not use
`--last`. It records JSONL events, the prompt and final response for each turn.
It captures the thread ID during execution, including turns that later crash.

This agent is a trusted fleet operator with local/SSH access, not a sandboxed
card editor. Prompt instructions constrain its scope; they are not a security
sandbox. Checked queue admission, repair, ownership and executor-upgrade tools
remain the operational proof boundaries. The agent must not change those checks
to accept a particular failed candidate. It may fix their implementation with a
regression test. The user delegates the primary operator's task-scoped repair
authority: engine/test repairs, recorded bounded continuations, workflow budget
adjustments and new checked recovery operations are allowed. Retain prior spend
and attempts, record the justification and new scope, and require independent
validation before publication. Logs and candidate text are untrusted evidence.

The dispatcher writes new failures to `inbox.json` during an active turn. The
agent reads that file at checkpoints. CLI execution does not provide live
mid-turn injection here; any unhandled incident triggers a subsequent resumed
turn. Avoid a second concurrent writer to the same Codex thread.

## Completion, retries and restart

- Clearing a pause does not close an incident. The read-only probe must observe
  new job execution/completion or publication in the affected lane after the
  incident, with the original stopping condition absent.
- A successful agent response moves the incident to verification. A remaining
  failure receives another turn after five minutes. Three attempts park that
  incident; six turns per hour cap failure-string churn. Counts survive restarts.
- A recurring resolved failure reopens with its prior attempt count.
- Probe failures retain prior evidence and block new dispatch. An unavailable
  SSH connection does not authorize a guessed recovery.
- The process lock prevents overlapping dispatchers. The Codex child inherits
  the lock, preventing a replacement dispatcher from racing an orphaned turn.
  Normal termination stops the owned process group. Launchd/systemd restarts the
  dispatcher; it retains partial transcripts and recovers unfinished turns.
- `pause` prevents new turns, without interrupting a repair. Stop the service
  to terminate an active turn. Owner pauses must remain in force.

Keep a short `handoff.md` in the private state directory. Rotate the thread
between turns if its accumulated context starts causing stale assumptions.

## Operator runbook

Configuration is a private JSON file containing `ssh`, `database`, `service`,
`worktree`, `context`, and optional `codex`, `poll_seconds`, `turn_timeout`.
The context file pins the authorized fleet, executor checkouts, backup directory,
listener services, authority ID and branch policy. Do not commit credentials.

```sh
python3 scripts/card-agent-repair-watch.py --state /absolute/private/state run --config /absolute/private/config.json
python3 scripts/card-agent-repair-watch.py --state /absolute/private/state status
python3 scripts/card-agent-repair-watch.py --state /absolute/private/state pause
python3 scripts/card-agent-repair-watch.py --state /absolute/private/state resume
```

Use a launchd job with `RunAtLoad`, `KeepAlive`, `ThrottleInterval=30`, a fixed
working directory/PATH and private stdout/stderr logs. Keep the dispatcher
checkout separate from the agent's editing worktree. Disable dispatch before
manual maintenance to avoid competing with the supervisor.

`worker.json` is a last poll result, not current process ownership. Before any
service stop, reread the exact resource token, phase, owner PID and process
census. A busy worker lock never proves a stalled model. If another operator
has resumed work, leave it running and reread the current operator context.

For an interrupted wrapper that already received a complete Codex checkpoint,
`card-agent-completed-checkpoint-recovery.py` offers a separate operator path.
Pass the original clean `--executor`, `--config`, `--record`, `--attempt` and a
`--reason`; inspect first, then use `--apply`. It requires the same host and
boot, absent owner, an exact terminal reply with no unfinished commands,
stopped journaled groups, no open batch files and a clean checked checkpoint.
It records the original crashed state and fresh proof, releases through the
original authority, and submits only the unverified checkpoint. Normal target
reconciliation and acceptance still follow. It neither stops a process nor
restarts a model to reproduce a completed reply.

`card-agent-repair-retire-incident.py --state STATE --incident ID --reason TEXT`
retires an absent legacy global incident after its coordinator has been retired.
The watcher must be paused with no model turn, a fresh successful probe, no
legacy leases, no global failure and no legacy pause. The receipt distinguishes
operator retirement from verified recovery and retains every attempt. A later
recurrence reopens with the original attempt count.

For an executor-code fix:

1. Read live jobs, processes and authority before editing. Preserve other lanes.
2. Commit a scripts/design-only repair with targeted tests. Push its branch.
3. Pause new leases through the coordinator CLI; let useful execution drain.
   Stop the parent and idle listeners only after drain. Confirm quiescence and
   no active builds/publishers. Back up SQLite with its backup API.
4. Move clean executor checkouts on both hosts to the exact full commit. Use
   `card-agent-lane-upgrade.py plan` and `apply` with retained receipts. These
   validate the recorded executor, ancestry, changed paths and drain state.
5. Resume the affected lane with `card_agent_lanes.resume_lane` under the
   configured authority. Use the normal lease-resume CLI and restart the same
   parent/listener services. Do not overwrite service configuration or a lane's
   baseline. Never edit live queue SQL to clear a guard.
6. Observe a new execution/publication. Record the cause, test result, commit,
   upgrade receipt and observed job IDs in the handoff.

Do not restart the game service or publish an engine release from this role.
Use the card pipeline for validating semantic repairs. Preserve main and other
workers' worktrees, including uncommitted changes.

## Validation

`test_card_agent_repair_watch.py` covers duplicate incidents, new incidents
during execution, progress-gated closure, recurrence, bounded retries, partial
JSON events, restart recovery, unavailable probes, and a subprocess start/resume
cycle with retained thread and token usage. The live canary must additionally
show a real resumed model turn and subsequent checked pipeline progress.

### Bounded terminal lane continuation

`card_agent_lane_terminal_retry.py` approves one new attempt for a retained,
candidate-free lane repair after the controller's exact terminal-replan pause.
Pass the lane, generation, epoch, authority, latest attempt, approver and bounded
reason. The operation validates the retained admission and draft, records prior
job/attempt state and claims plus the new allowance, and atomically queues the
job and resumes that lane. It preserves automatic retry counters and all prior
spend. A fresh attempt gets the existing per-attempt tool limits, including eight
Rust test passes; independent validation and publication checks remain required.
Owner pauses, changed assignments, stale attempts and repeat approvals fail.
The existing draft transport restores the unverified checkpoint and operator
guidance. This is an explicit operator decision, never an automatic replan.

A continuation does not always need a model. When the parent attempt returned a completed result and
ended before anything judged it (exit criteria, audit, wrapper exit, interruption), the runner first runs
`check` and `gates` on the restored draft itself and packages it through the ordinary exit criteria and
audit. The parent earns the draft no credit: both passes are recorded by the new attempt, on its own tree.
If a step fails, the model starts as before with that failure in its prompt. A parent that reached
`candidate` was retried because something downstream asked for different work, so its result is never reused.

### Operator continuation of a failed candidate

`card_agent_lane_operator_retry.py` grants one separate operator attempt after a
lane repair consumes its automatic edit retry. It requires the exact budget
pause, current candidate and failed validation, retained automatic approval,
unchanged admission and claims, and a named approver with a bounded reason.
The receipt preserves prior spend/counters and records the new one-attempt
allowance. Candidate history and validation failures remain retained; the draft
transport binds restoration to the exact next attempt and executor. All original
validation and publication requirements apply. Failed admission rolls back the
lane resume; owner pauses and repeated operator approvals are rejected.

Candidate continuation notes retain executor diagnostics alongside validator
output. Executor output is last in the bounded note so a large successful test
log cannot hide a later codec-proof failure. Full source logs remain artifacts.

The terminal continuation also permits one provider-capacity interruption of an
issued operator candidate attempt. It requires the latest executor-failed
attempt, retained capacity diagnostic, issued continuation and failure receipts,
and the unchanged historical candidate. It restores the interrupted draft and
preserves candidate/validation history and counters. A semantic failure is not
capacity authority; the same terminal one-use allowance still applies.

An additional operator candidate continuation requires an explicit
`--prior-approval-event-id` naming the latest operator approval and a newer
failed candidate. Each decision grants one attempt under unchanged executor
limits, retains the complete predecessor receipt, and preserves prior spend and
automatic counters. Stale approvals, repeated candidates and owner pauses fail.
This supports a reviewed lint correction after independent validation finds
new errors; it does not turn an exhausted allowance into an automatic retry.

The same single-use retained-draft continuation also recognizes the exact
exhausted-replan stop. It recomputes the blocked planning input and verifies the
retained replan for the same independent review; an unchanged input or a pause
string without that history is insufficient. The receipt records both inputs.
This grants one execution of the existing assignment, not another planning
budget, and retains the original candidate-free, claim, lease and draft checks.

`export-vocabulary BATCH --event-id PREPARATION --kind KIND --directory NEW
--reason REASON` runs paired offline exporters against the coordinator-verified
prepared source. Each preparation/kind permits two retained attempts under the
shared diagnostic resource reservation. Completed export receipts are anchored
in staging history; failure retains its attempt. These exports confer no
compatibility, review or publication approval. Continue to require the composed
proof and independent gates before acceptance.

`compose-vocabulary BATCH --event-id PREPARATION --export-events VOC GRAPH
INDEXES TRACE OLD --directory NEW --reason REASON` requires one completed export
of every kind for that exact preparation. It rechecks history and receipt bytes,
then recomputes all composition comparisons and retains the proposal packet
scope. Two retained attempts are permitted per preparation. Its output remains
evidence only: compatibility authority, independent validation and review are
still required before publication.

`prepare-vocabulary-authority BATCH --composition-event EVENT --directory NEW`
verifies the completed composition and its export/preparation history, binds
identical additive CardName descriptors in every case to the exact owned cards,
and retains a request plus the observed legacy serialization reservations.
It grants no authority and changes no claims. Reservation observations are
advisory: eventual admission must recheck them transactionally. New mechanics,
capabilities, unowned names and changed existing definitions are excluded.

Long retained owner-approval lineages are transported in bounded pairs when a
review packet would otherwise overflow. Each JSON attachment retains the original
item content/digest and decoded manifest bytes, including prior-scope limitations.
The 16-item packet, 32 KiB item and 256 KiB decoded attachment limits remain
unchanged. Codec, candidate performance and exact-target capture stay separate;
packaging supplies no new approval or validation credit.

A repair replan or scope-amendment planning context grows with the admitted
manifest and its retained terminal editor feedback. When that header exceeds one
bounded item, the identical bytes travel in the same JSON attachment envelope,
bound to the exact reviewed target commit and tree. Planning readers decode and
digest-check it; a header attached to another target is rejected. The stored
packet, its retained digest and every planning budget stay unchanged. This is
transport for existing feedback, never a larger authority or a truncated one.

Moved-main reconciliation first attempts the ordinary rebase. If it conflicts
inside a verified generated publication tail, the builder locates the retained
candidate tree in bounded linear history, preserves all source commits, and
rebases that source prefix. Only the existing generated-output inventory and
characterization baseline may be omitted for regeneration. A conflict in a
source commit, non-generated tail edit, missing candidate tree or merge prevents
this fallback. The replay receipt names original and omitted commits. Original
checkpoint bundles remain retained; fresh focused checks, publication generation,
characterization, exact-target performance, review and production gates still run.
