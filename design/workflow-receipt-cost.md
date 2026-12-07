# Workflow receipt cost

Status: active

Progress: step 1 (`scripts/card-agent-workflow-receipt.sh`) is in; steps 2 to 4 are proposed.

Measured 2026-09-18 on the workflow lane at `7a1fcd0ee` (303 modules, 1,008 workflow inputs).

## Where the time goes

| Run | Wall | Module-seconds |
|---|---|---|
| Receipt for `9eddc4355`, produced on the six-core Mac beside a live integrator | 1,185 s | 13,769 |
| Receipt for `7a1fcd0ee`, produced on ralph (32 cores, three model workers building) | 106 s | 1,110 |

The twenty-minute receipts came from where they ran, not from what they ran. The same modules
cost twelve times more on the loaded laptop. Produce receipts on ralph and copy them.

On ralph the lane is bound by process creation. One traced run spawned `git` 111,264 times, `ps`
1,388, `cargo` 330 and `python3` 297. Five tests in `test_card_agent_lane_settled_admission` issue
10,605 `execve` calls. Each module also pays about 0.25 s to import the fixture chain before its
first test. What did not help, measured: `TMPDIR` on tmpfs (106 s), `core.fsync=none` with
`gc.auto=0` (117 s, and it breaks one fixture), and 28 jobs instead of 12 (134 s).

## What a receipt has to cover

A receipt binds one digest over every workflow input and requires every workflow module, so any
edit to any input reruns all 303. Static import closures cannot narrow that: function-level imports
and script-name strings make the median closure 359 of about 400 files. Tracing what each module
and its Python children actually open gives a median of 91 files (p90 154). Against the last 62
workflow commits on main, rerunning only the modules whose traced inputs changed would have run a
median of 26 modules (213 module-seconds, about 20 s wall) and a mean of 101. 35% of commits still
rerun more than three quarters, because they touch hubs that 230 to 280 modules load:
`card_agent_process`, `card_agent_paths`, `card_agent_profiles`, `card_agent_store`,
`card_agent_contract`, `card_agent_resources`, `card_agent_reports`, `card_agent_review`.

## Plan, in order of return

1. **One command that produces a receipt on ralph.** Push the commit, add the pinned checkout, copy
   `research/snapshots`, run the lane, check it with `workflow_test_lane.py require`, copy the receipt
   back. About two minutes end to end today, with no test changes. The steps are currently manual.
2. **Build fixture repositories once.** `create_repo` and the lane, epoch and integrator fixtures
   rebuild the same repository with dozens of `git` calls per test. Build each distinct template once
   per run under the runner's temporary directory and hand each test a copy (`cp -a`, or
   `git clone --local --no-hardlinks` where the test needs an origin). Tests keep real Git; only the
   repeated construction goes. The ten slowest modules hold a fifth of the lane, and most are of this kind.
   Expected: the lane in well under a minute on ralph.
3. **Record traced inputs per module and reuse unchanged results.** The runner sets an audit hook
   (through `sitecustomize`, so Python children are covered) that records the workflow inputs a module
   opens. The receipt stores, per module, that list and its digest. A later run reuses a module's
   passing result when the test file and every recorded input are byte-identical, and reruns it
   otherwise. A module that spawns `sh`, `bash` or `node` (eight today) also depends on every `.sh` and
   `.mjs` input. A change to the lane policy, the runner or the receipt code reruns everything. The
   receipt stays complete: every module carries either a fresh result or a reused one bound to the
   same input digests, and `require` recomputes those digests at the tested commit. Reuse is only
   taken from a receipt whose own `require` passes. Median commit: about 20 s.
4. **Retire the legacy lane** (below). Fewer modules, and thinner hubs so step 3 reuses more.

Step 3 changes what a receipt attests, so it needs its own review: the trace must fail closed (a
module whose trace file is missing or unreadable is never reused), and one scheduled full run per
day guards against an input the hook cannot see.

## Retiring the legacy lane

Only 87 of 394 production modules (14,700 of 84,000 lines) are unreachable from the live services
today, and six workflow test modules test only those. The rest of the legacy code is imported by the
staging path through 40 seam modules; `card_agent_epoch_checkpoint` alone is imported from 29 places,
`card_agent_lanes` from 17, `card_agent_epoch_repair` from 15. At run time staging still uses the
legacy `queue.sqlite` and its directory for four authorities:

- card inventory and claims, which campaign intake reserves and admits from;
- the fleet resource ledger that every model slot is reserved in;
- the canary fence recorded in the legacy history;
- the shared publisher ledger (`rolling-19c0c62f2`) that publication and settlement lock and verify.

So retirement is three steps, each deployable at a drained boundary:

1. Delete the unreachable modules, their tests, prompts and design notes. No behavior changes.
2. Move the four authorities into the staging database with a checked one-time import, and drop the
   `legacy` and `ledger` settings from the driver, coordinator, dashboard and repair configs.
3. Delete the legacy lane, epoch, canary, workset and coordinator modules and inline what the seams
   still need (checkpoint validation, candidate provenance, the draft contract).

The 41 unlanded lane-repair commits on `origin/codex/result-resubmit` and the lane disposition work
on `wip/lane-repair-disposition-v2-20260909` are not needed and can be dropped with step 1.
