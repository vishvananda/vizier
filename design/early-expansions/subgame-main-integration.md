# Shared subgame and backend baseline

Status: implemented

The project owner requested a shared `main` baseline on 2026-09-06 so the
backend performance worker can build on the subgame foundations. Publish the
six M5-B additions that pass admission instead of waiting for Shahrazad. Keep
Jihad and Ydwen Efreet partial for architecture review, and Shahrazad pending.
Production deployment still requires the coordinated rollout and release checks.

## Integration

The subgame branch rebases onto backend commit `7ef4916da`. Preserve the
backend's shared permanent-set predicates and conditional static contributions;
do not restore the superseded intrinsic power/toughness implementation.
Retain selected-game isolation when evaluating those contributions.

The requested ability-source commit `b36c14630` is included as `09aaa8dbd`.
Host API 1.6 exposes independent stack ability identity, source handles,
source definitions and exact ability text. Preserve the optional-field and
hidden-source tests during subsequent rebases.

The six admitted additions give the repository 451 supported identities:
ATQ 85/85 and ARN 75/78. Generate the set and combined packs, support catalog,
coverage indexes and compiler audit from the verified shards. Run the ordinary
checks without `--pending-set-case` exceptions. Keep the partial cards' evidence
in the comprehensive suite. Shahrazad's audit still rejects the unavailable
subgame capability.

The 453-card publication trial passed 1,083 conformance cases but failed the
architecture ratchet. Jihad introduces single-consumer
`ActionKind::ChooseEntryColor`; Ydwen introduces `CreateBlockingProhibition`
and `MakeObjectsUnblocked` in both `ActionKind` and `EffectSpec`. The 445-card
census had not counted these consumers. Preserve the shrink-only ratchet and
review these operations for reuse/consolidation before admitting the two cards.
Compare the color operation with the existing entry-choice family, and the
combat operations with the existing combat-membership and restriction paths.
Keep their compiler, runtime and test implementations in this baseline. Their
generated evidence shards remain recoverable from `7ef4916da`; regenerate them
through the admission workflow after the architecture review passes.

The default corpus gate also exposed empty foundation references for Desert,
Tetravus and the Urza lands. Link the existing colorless-mana, nonmana land
activation, entry-counter and token-retirement cases in their support shards.
Do not weaken the verified-card gate or add unrelated rule coverage.

## Worker handoff

After the push, commit the performance worker's own changes in its worktree,
then fetch and rebase that branch onto `origin/main`. Do not cherry-pick the
subgame commits one by one. Both lanes should use short, verified increments
on top of this shared history. Leave the other worker's files untouched while
publishing the baseline.

The performance worker retains the guarded-condition query cost and
consolidation/throughput audit described in the
[condition report](../early-expansions.md). The subgame worker retains the
full [Shahrazad acceptance contract](subgames.md#slices-and-acceptance), including
departure during pending work, absent-player operands, return/setup audits and
admission evidence. The continuation increment retains completed turn replacements
through constrained and optional untap decisions; its checks and private-field
reservation are in the [continuation notes](subgames.md#retain-turn-choices-through-untapping).
The [absent-player increment](subgames.md#resolve-effects-without-an-active-player)
reuses the evaluator's dependency invalidation without changing compiled card
bytes. Preserve that behavior when changing selected-game queries.

Do not deploy this checkpoint. Reconcile the existing Worker schema 5/6 bridge
and retained-host behavior, then run the coordinated
[ability presentation rollout](../oracle-rerendering.md#stack-ability-source-presentation).
Do not activate a frontend that requires a newer host before that rollout.

## Validation

The first merged 445-card binary set passed 1,473 native tests with five ignored
and no failures. The 453-card trial also passed all 1,083 conformance cases,
including final checkpoint and replay checks. Its architecture failure above
prevented admission. Preserve both trial logs; do not report them as the final
451-card validation.

The merged browser host passes 359 unit tests, type checking, bundle build and
the client WASM ABI/provenance checks. All-target/all-feature Clippy passes.
The 21 Python policy-test modules and 68 compliance-framework tests pass.
The Chrome harness passes 23 hit tests and completes a game between two
isolated contexts; it closes its disposable browser after the run.

All 24 characterized command traces match the prior subgame baseline and the
backend baseline. Compared with the prior subgame baseline, the added Jihad
candidate changes 22 event-chain hashes and 24 state hashes, matching the
backend's documented catalog-ID audit. Against `7ef4916da`, seven event chains
retain this lane's turn-order/opening-state changes; the subgame fields change
the state hashes. No characterized command trace changed at integration.

The final 451-card run passes 1,473 native tests, with five ignored and no
failures, from 1,478 selected tests. All 1,083 conformance cases and 68 framework
tests pass without pending-case exceptions. Set artifacts, nine generated
coverage indexes, the support catalog and the architecture ratchet pass.
The rebuilt browser bundle passes the 23 Chrome hit tests and the two-context
game again. The harness uses a separate disposable profile, not the user's tabs.

Native execution took 48.23 seconds wall, 144.27 user CPU and 17.01 system CPU
with four jobs. Compilation took 281.79 / 439.46 / 40.27 on this loaded host.
These validation costs do not establish replay throughput. Logs use
`target/verify/shah-rebase-7ef-*` and `target/verify/shah-main-*`; the final native
manifest is `target/verify/shah-main-451-binaries.json`.

Reference performance, Worker schema reconciliation and production deployment
remain open; this checkpoint does not claim those gates. The backend worker's
later `3867476f9` performance commit and its uncommitted query-cache work remain
in that worker's lane. Rebase that work onto this shared baseline before the
next integration.
