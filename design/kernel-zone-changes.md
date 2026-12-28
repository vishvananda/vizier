# Shared kernel: zone-change planning

Status: active

This implements the next logic seam in the shared engine integration plan. The
full plan currently lives on `codex/contraption-design` (progress record at
`38be0465e2`). Its section 3 chooses generic procedures over state-access and
rule-hook traits; each game keeps its own storage. The kernel branch already
contains the identity, region, turn, layer-part, projection and
recipient-knowledge seams and the contract kit.

## Implemented boundary

[`vizier-engine::transition`](../crates/vizier-engine/src/transition.rs) now owns
the simultaneous zone-change planning procedure:

- Validate every source before invoking rules: nonempty batch, live generations,
  distinct source objects and one source game.
- Run a replacement hook and then capture each transition from the unchanged
  pre-transition state, reserving consecutive last-known identities locally.
- Run the game's departure-expansion hook after all snapshots have been captured.
- Copy only touched memberships, keyed by game, region and optional container.
  Remove all sources before inserting successors in request and successor order.
- Resolve top, bottom and explicit positions using the region's declared order,
  and reject invalid placement or mismatched successor/placement counts.
- Advance successor generations with checked arithmetic.

`ZoneChangeState` exposes live-object ownership, the snapshot allocation cursor
and membership copies. `ZoneChangeRules<C>` supplies replacement, snapshot and
successor construction, and departure expansion. Transition and successor
traits expose only the identities and locations required by the planner.
The context retains pinned definitions and game characteristic rules.

The [Magic adapter](../crates/vizier-magic-state/src/state/transition_kernel.rs) delegates
to the existing leaving-battlefield replacement, characteristic/visibility
capture, face and representation rules, and merged-permanent split. Magic
retains relation and extension-record changes and the validating committed-event
reducer. The shared result is a proposal, not permission to mutate a state.
Reducer and planner use the same placement-index implementation.

Existing Magic paths, error variants, event payloads, codecs and hash profiles
are preserved. `RegionPlacement` and `ZonePosition` are reexported from their
previous paths. No serialization version changes are needed for this seam.
No existing test was moved or renamed, and no serialized-boundary source was
moved; the landing inventory must include the newly added tests alongside the
earlier extraction's outstanding test-identity updates.

## Proof and remaining work

The [contract kit](../crates/vizier-engine-testkit/src/transition.rs) checks
deterministic planning, source preservation, and empty/duplicate refusal. The
reference state exercises simultaneous departures, retirement, all region
orders, cross-game destinations, containers, stale sources, missing membership,
late placement failure, snapshot and generation exhaustion, replacement-before-
capture ordering, split-before-placement ordering, and hook failure propagation.
Magic runs the same contract with actual card objects and checks reducer replay.

Use `scripts/check-kernel.sh` for the kernel loop and game type-check. Before
landing, retain the integration plan's full conformance, compliance with
PlayerView, frozen hash and wire checks, and parity gate. Development checks
and their outcome are recorded below; they do not replace that landing gate.

Development validation on this branch:

- `scripts/check-kernel.sh --fast`: passed, including ten new reference planning
  and hook tests (91 tests across core, kernel and contract kit, including the
  core documentation test).
- `cargo check -p vizier-magic --lib`: passed.
- `cargo clippy --workspace --all-targets -- -D warnings`: passed.
- `cargo test -p vizier-magic --lib state::transition_tests -- --nocapture`:
  all 15 passed, including the merged-component departure helper and the new
  kernel contract/replay test.
- `cargo test -p vizier-magic --lib unearth_tests -- --nocapture`: both passed,
  exercising the production departure-replacement hook.
- `cargo check -p vizier-structure`: passed.
- `python3 scripts/check-card-scale-architecture.py check`: passed.
- Changed Rust files pass formatting checks; `git diff --check` passes.

The subsequent [extraction record](kernel-extraction.md) tracks cost arithmetic,
layer ordering, neutral records, compliance infrastructure and search. Full cost
stage orchestration and resource/permanent-status payloads need a coordinated
payment seam. This planning seam leaves zone-change reducer internals,
game-specific object construction and relation/record rules with Magic.
