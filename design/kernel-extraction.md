# Shared engine extraction before backend coordination

Status: implemented

This pass implements independent Phase 1 shared engine work on a separate
kernel branch without merging into the backend. It stops where the remaining
work requires substantial edits to files the card workers change heavily. The
accepted integration plan is on `codex/contraption-design`; this page tracks
work in this checkout.

## Working boundary

Keep the existing game state, wire formats and public Magic paths. Extract
shared procedures over game-owned state and rules, and retain thin adapters.
No backend merge, worker repin, publication or protocol/content format step is
part of this branch's current work. Existing exhaustive recipient mappings must
remain exhaustive when the eventual game-vocabulary changes are coordinated.

History through `e19c064052`, September 12 through October 4, gives the following
commit counts. These are a collision guide, not permission to rewrite a hub:

| File | Commits | Current approach |
|---|---:|---|
| `state/entity_cost_mapping.rs` | 0 | Shared record/mapping candidates |
| `game/payment_requirement.rs` | 7 | Delegate quantity arithmetic only |
| `compliance/src/syntax.rs` | 0 | Move lexical/structural parsing; retain Magic header policy |
| `compliance/src/adapter.rs` | 12 | Extract framing; retain compilation and execution |
| `state/entity.rs` | 23 | Small aliases for neutral records; keep Magic constructors |
| `game/cost_increase.rs` | 26 | Delegate the isolated reduction helper |
| `game/payment.rs` | 87 | Leave payment orchestration for coordination |

The original integration audit also identifies `rules/model.rs`, the content
compiler and renderer hubs, `triggers*.rs`, and projection dispatch as hot.
Cold search algorithms and compliance infrastructure remain planned independent
extractions; reaching a hot payment seam does not finish those safe tasks.

## Progress

1. [Zone-change planning](kernel-zone-changes.md) is shared through state-access
   and rule-hook traits. Magic keeps its object payloads, replacements and reducer.
2. Shared cost alternatives, components, adjustments, minimums and stage tags now
   live in `vizier-engine::cost`. Magic keeps `LockedCost` and its constructors,
   resource units and payment records. Shared scaling and bounded reduction use
   `ResourceRequirement`; Magic alone selects generic mana as reducible. The
   payment protocol, payer choices, source activation and cost-stage orchestration
   have not been extracted.
3. `vizier-compliance-core` owns lexical/structural parsing and MTCB 2 framing.
   The Magic adapter retains required headers, vocabulary, catalogs, fixtures,
   execution and observation. Existing entry points reexport the same types.
   The shared parser uses `serde_json` only for the existing string-literal
   decoding. Batch header reads now stop at the existing limit before allocating
   an arbitrarily long line; accepted frame bytes and error categories stay the
   same. Core tests use game-neutral fixtures, with no Magic content dependency.
4. `scripts/check-kernel.sh` includes the compliance core. Dependency policy checks
   the actual resolved Cargo graph for game dependencies from shared crates,
   including the shared crates' own test dependencies and transitive build edges.
5. Layer dependency ordering now uses `vizier-engine::effect_order`. Magic keeps
   candidate selection, its layer vocabulary and its explicit choice of stable
   timestamp fallback on cycles. The shared algorithm preserves occurrences,
   layer boundaries, dependency precedence and tie order.
6. Designation records and their reference mapper, target groups and divisions,
   and positive counter bags are kernel-owned. Magic supplies target/value/source/
   lifetime types and the counter-count limit, with aliases at the old paths.
   Canonical designation encoding is kernel-owned too; Magic supplies its value,
   source and duration encoders. A parity test compares that encoding with the
   existing state-hash traversal.
7. `vizier-search` owns minimax, MCTS, belief ensembles, joint planning, proof
   search, transposition/proof tables, scores, budgets and the linear model.
   Magic reexports the public entry points, retains its feature encoder and
   calibration, and converts its feature-artifact pins at the model boundary.
   Slot count is a const parameter; the existing model text formats are retained.
8. The search position's optional proof hooks are now `resource_loop_witness`
   and `assume_unbounded_resources`. Quantities have a game-defined stable kind
   order, and growing kinds are indices rather than a six-kind bitmask. Proofs
   refuse mismatched vector lengths and any decrease, retain the own-actor-path
   restriction, and let the game decide whether growth certifies repeatability.
   Magic's decision/objective adapters still use its existing mana-loop rules.
   Step MCTS accepts a game-owned step position with its own action type; the
   Magic wrapper still chooses its existing policy and whole payments.
9. Search activities, nested spans and cutoff counters have one shared owner in
   `vizier-search`. Magic retains rules-specific counters and combines cutoff
   counts when ending a session. Production builds without profiling retain
   empty cutoff/span calls; a counter-only feature supports adapter tests.

## Validation

The fast loop passes 169 tests: 27 core unit/documentation tests, 57 engine tests,
14 contract-kit/reference tests, seven compliance-core tests and 64 search tests.
It takes about eleven seconds warm on this checkout. Search with all features
passes 68 tests, including the profiling tests. New search cases cover eleven
resource kinds, mismatched/decreasing resource witnesses, distinct root/step
action types, configurable model sizes and artifact pins. The dependency guard's
seven Python tests, the resolved 239-package graph and the card-scale architecture
check pass. Workspace Clippy with all targets and warnings denied passes, as do
workspace formatting and the Magic profiling-feature library build. Magic's full
library suite passes 1,863 tests, with its existing diagnostic listing ignored.
All 353 compliance library tests pass, including single/batch equivalence and
the library's PlayerView agreement cases. The workspace structure check and
`git diff --check` pass. The complete release/landing gate remains separate below.

The 58 algorithm tests moved from `vizier_magic::bot_search` to `vizier_search`,
retaining their suffixes (`joint_planning::tests`, `planning_tests`, `proof_tests`,
and `tests`, including nested modules). The four feature-gated span/activity
tests moved from `vizier_magic::state::{profile,search_profile}` to the corresponding
search modules. Existing Magic linear-model tests remain at their old paths.
Include these moves in the landing inventory review alongside the earlier
recipient/projection moves; no test was dropped to hide a failure.

## Coordination boundary

The independent Phase 1 algorithm and compliance extractions are implemented.
The next cost step needs state-access and rule hooks around the actual stage
orchestration, not just its records and arithmetic: `game/payment.rs`, cost-source
selection, `LockedCost` construction, mana units and permanent status. Their
Magic-specific fields cannot become generic without changing the payment and
announcement consumers that card foundations extend. Stop this branch's
independent extraction here and agree that seam with the backend/card workers.

The other remaining Phase 1 steps also require coordination: event extension
dispatch, registered state-based/loss rules, trigger matchers, target predicates
and restrictions cross `command_boundary.rs`, `triggers*.rs`, `rules/model.rs`
and projection/admission mappings. The game descriptor and PlayerView client arm
are planned format steps. The content/text registry and extension arms belong to
the subsequent coordinated content phase; they are not part of this cold pass.

Landing remains a separate operation under the integration plan: required-test
inventory acceptance (including the earlier moved test identities), full
conformance and compliance with PlayerView, frozen hashes, wire checks and parity
must run on the coordinated backend base. This branch has not performed that
landing or claimed those release checks.
