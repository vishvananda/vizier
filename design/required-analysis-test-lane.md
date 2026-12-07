# Required engine analysis test lane

Status: active

The lane is implemented. Complete verification is in progress.

On 30 September the owner authorized an independent bot lane outside normal
backend build and rollout. Its exact inventory now owns the two search-policy
tests previously in this lane; all their assertions and budgets remain. The
sixteen engine reconstruction, privacy, payment and wire audits remain required
backend coverage. This is an explicit change to the earlier search ownership
below, not a move of engine invariants to an optional sweep. See the
[bot lane contract](bot-test-lane.md).

The owner permits an adjacent required lane for slow engine tests that cannot
be made reliably fast. This lane is separate from the workflow lane, which
still runs only for workflow changes.

## Evidence

The full mainline gate at `ed1d2a386` reached 311.25 seconds of test execution
under the approved 600-second local aggregate allowance. Twelve tests exceeded
the individual ten-second ceiling. Eleven completed; the targeted-payment
policy search reached the runner's 30-second watchdog and canceled later work.
The canceled results are not independent engine defects.

An individual diagnostic used the identical compiled binary, without rebuilding:

| Test | Wall time | Child CPU | Result |
| --- | ---: | ---: | --- |
| Departed-reference/private-history comparison | 10.13 s | 9.90 s | Pass |
| Targeted-payment policy search with excluded cycles | 56.94 s | 55.33 s | Pass |

The search performs up to 16,384 nodes and 655,360 rules-work units to establish
a completed depth-one result under the current search semantics. Its retained
assertions require completed depth, no interruption, truncated action coverage,
and an available action. Lowering its search budget is not a valid timing fix.
The diagnostic is not a passing production gate.

The subsequent `f2e05994b` full primary run completed successfully in 332.83
seconds and exposed six more individual overruns that the earlier canceled run
had not reached: captured-root budget search, recursive role allocation,
hidden twins, recursive counterspell closure, recipient-graph identity rejection
and random-game graph round trips. They took 10.26–26.01 seconds. The declared
analysis inventory now contains all eighteen measured workloads; every test's
assertions and inputs are retained.

Under concurrent host work the same targeted-payment search later reached the
initial 120-second analysis watchdog. The twelve-case analysis stage spent
233.20 seconds and one large crate ran its long cases serially while another
test worker was idle. The production command now schedules individual analysis
cases within its existing job bound. Analysis has 300 seconds per case and a
separate 600-second aggregate allowance, accounting for the observed contention
without changing the primary ten-second limit or product performance budgets.

Detailed evidence is retained under
`~/.vizier/card-pipeline-mainline-evaluation-20260912/production-ed1d2a386/` and
`slow-tests-ed1d2a386/`. The bot development worktree is clean on main
`e6c15b79a`; the older bot gate worktree contains uncommitted cache-verification
and iteration-tool experiments, not a reviewed replacement for these checks.

## Implementation boundary

`scripts/run-rust-tests.py --lane primary|analysis` partitions the unchanged
canonical inventory using `policy/required-analysis-tests.json`. No Rust test
needs an ignored annotation. `scripts/verify.py` runs both commands against the
same compiled manifest, checks their union and disjoint ownership, and enforces
their separate clocks. Long analysis cases run as individual processes within
the same job limit, so a serial batch from one large crate cannot leave an
available test worker idle. Compilation is still shared. The verifier embeds the independently readable analysis receipt
in the production report. The publication proof requires that receipt whenever
the tested source declares the analysis stage. The policy itself is protected
workflow input. Workflow publication-proof tests stay in the workflow lane.

1. Declare an exact, committed inventory of required analysis tests and their
   reasons. Start with the twelve measured overruns; check their identifiers
   against the complete canonical inventory. Do not classify by a substring
   supplied by an agent or dynamically omit a newly slow test.
2. Keep all current assertions, inputs and sample counts. The ordinary native
   lane retains its ten-second per-test ceiling. The adjacent analysis lane has
   an explicit 300-second per-test ceiling and a 600-second execution allowance.
   Compilation remains shared preparation, outside both execution timers.
3. Run the adjacent lane from the same immutable compiled-test manifest. Give
   it a separate command and report, and include it in the full required gate
   before publication. Initially run it on every full engine gate; conditional
   receipt reuse is a later optimization that needs proven input binding.
   It must never become an optional scheduled lane for unique invariants.
4. Preserve the complete canonical test inventory and prove the exact partition:
   each required test executes once in one required lane. If Rust ignored-test
   annotations route slow cases, the adjacent lane must explicitly execute every
   declared case and reject ignored, missing, duplicate or unexpected results.
   Preserve the separately scheduled sweeps and their existing classification.
5. Report primary and adjacent execution time separately and report their sum.
   Keep the primary local/warm/reference ceilings at 600/60/120 seconds. Enforce
   the adjacent allowance independently; do not disguise it as preparation or
   inflate the primary profiles. Native/browser end-to-end limits stay fixed.
6. Extend production-gate proof validation to require the adjacent report/stage
   for source revisions that declare this lane. Every in-turn preflight and
   independent validator must execute and verify the same checks. A missing or
   failing adjacent result must prevent publication before the model submits.
7. Test exact partitioning, canceled/missing coverage, independently enforced
   timers, retained proof requirements and zero workflow tests on engine runs.
   Run the complete separate workflow suite for the final tooling revision and
   then a full production gate on the preserved mainline candidate.

The larger models receive these commands and reports through the existing full
preflight. This changes the placement and explicit budget of long required
workloads; it does not add a model review, an external repair round, a second
compiler, or a second implementation of engine behavior.
