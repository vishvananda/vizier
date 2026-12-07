# Independent bot checkpoint

Status: active

10 September 2026. Research checkpoint; broader engine and browser work remain unfinished.

## Current direction

The [internal/recipient engine transition](recipient-engine-transition.md) owns
the implementation sequence. It reuses the
[generic-state components](bot-generic-state.md#implementation-progress):
native semantic answers bind numeric, mode, scalar, object, undivided target and
mana choices inside each hypothesis, and staged production setup installs object
placement, timing and sampled mulligan memory before ordinary boundary
processing without replaying historical entry triggers.

The native reference graph is at schema 25. Through shared production types and
identity mappings it exports stack source/target closure, choices, paid costs,
activated and trigger facts, historical characteristics, permanent history,
relations, counters, stored choices, representation, locations and
incarnations, live battlefield rows, public zones, combat, turn state, the priority window,
players, effects of every family and retained ability occurrences. The
[coverage ledger](bot-state-coverage.md), [trigger design](bot-trigger-state.md)
and [checkpoint audit](recipient-checkpoint-audit.md) own each family's limits.
The observation side has a native cursor and canonical record binding. It
has library and hand knowledge, with a batch reducer, source adapters, a
fresh export and a checkpoint codec; see the
[observation contract](recipient-observation-contract.md). Effects of every
family reconstruct in a fresh root with their retained sources. The
recipient envelope carries knowledge, the reference graph and current rights
under a header that names each family
([envelope](recipient-checkpoint-envelopes.md#envelope-codec)). A fresh
checkpoint resumes search from its bytes alone.

There is no importer for sources other than Vizier.
Roots still reject pending decisions, which search reaches by replay, and
face-down cards, teams and live snapshot successors. Full-deck duels,
strength and browser integration remain open.
V8 admission, existing wire contracts and frozen artifacts are unchanged, and the new
native components have not been ported. Deadline reliability remains open
(13/14 on the complete recheck, after 10/14 initially). The paired slow-case
checks pass for both baseline and candidate but do not establish sufficient
margin.

The [worker cost profile](bot-search-performance.md#worker-deadline-cost-profile)
locates the remaining slow-case cost primarily in search, with full state hash
construction appearing in 35% of sampled worker stacks. All 18 retained-artifact
decisions pass this diagnostic's default deadline, but broader reliability
remains open. Production validation and timing limits remain unchanged.

The user confirmed reuse of the existing engine rather than card-by-card bot
support. The transition plan builds on [generic production state](bot-generic-state.md)
and supersedes its reconstruction and history assumptions. The missing abstraction is visibility-safe state and
transaction construction; search already executes the real engine. The native
inventory audit records current restrictions and supplies unchanged real decks
for regression. It does not expand supported mechanics or claim full games.

The first executable audit uses the hash-verified staged Adventure pack and
actual recipe/starter source. Its fixed matrix has 504 cases: eight monsters,
20 two-color starter main decks, their 20 full inventories, 160 matchups and
296 Revised definitions. All pass the global rules gate; 28 pool definitions
pass V8 admission, but zero complete monsters/starters/matchups do. Elementalist
has exactly Unsummon and Fireball as definition blockers. These sampled
starters cover ten unordered color pairs and two fixed seeds; no saved campaign,
mono-color or reversed-color case is claimed. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-admission-audit-v2`.

Reproduce with `cargo build --locked -p vizier-magic --example simulation_admission`,
then `node scripts/audit-adventure-simulation.mjs ADVENTURE_REPO
 target/debug/examples/simulation_admission NEW_OUTPUT_DIRECTORY` (one command).
The frozen `inventories.tsv` and `cardpack.vzc` also run directly through the
archived executable, without importing or changing Adventure state.
The diagnostic passes six native API tests and two CLI tests; the combined
library suite passes 1,147 tests; workspace Clippy, architecture and formatting
pass. The final CLI produces byte-identical results for all 504 frozen cases.
No released profile, schema or game behavior
is widened by this diagnostic.

## Current resumption

The branch was rebased onto main `e016182ab` on 10 September 2026, which
includes card integration epoch-0008. On the rebased tree, Clippy, the
architecture check and all workspace tests pass except one frontend-asset test
that needs a built `web/dist`. The 455 bot tests are accepted in
`policy/required-tests.json`.
Local branch `backup/bot-public-analysis-pre-rebase-20260910` keeps the
pre-rebase tip, so commit IDs cited by earlier evidence and audits remain
reachable. Rebase again at integration checkpoints.

**Next:** close the Phase 0/1 gate in the
[checkpoint audit](recipient-checkpoint-audit.md#nested-coverage-worklist).
Combat and turn are done (graph schemas 15–16). Pending-work encoders are now
exhaustive, with a variant round-trip matrix
([pending work](recipient-checkpoint-audit.md#pending-work-traced-production-owners)).
Text-word restore is fixed and every untraced pending stage resumes from
bytes. Every reachable program-evaluation variant resumes from bytes, and the
unreachable ones are pinned. Every nested `MagicStateRecord` encoder is now
exhaustive, with a byte-identical 1,814-checkpoint digest corpus
([state codec](recipient-checkpoint-audit.md#state-codec-guard)). Knowledge
rights are traced and continue from bytes; identity rotation now revokes stale
region grants ([knowledge rights](recipient-checkpoint-audit.md#knowledge-rights-traced-production-owners)).
Required versus optional facts for both envelopes are defined in the
[envelope review](recipient-checkpoint-envelopes.md). A continuation sweep
restored the engine before every tracked command in the library suites: 18,566
boundaries continued identically, 4,703 of them from checkpoint bytes
([sweep](recipient-checkpoint-audit.md#continuation-sweep)). That closes the
Phase 0/1 gate with named native-only and unproduced families. This branch may
bump persisted codec versions for later phases; see
[parallel development](recipient-engine-transition.md#parallel-card-development-and-integration).

Then, in order:

1. Effects of every family export in schema 19, and `reconstruct_effects`
   rebuilds them in a fresh root with their exact retained spell, permanent
   and activated ability sources
   ([effect reconstruction](bot-state-coverage.md#effect-reconstruction),
   [retained sources](bot-state-coverage.md#retained-source-construction)).
   Triggered occurrences and witnesses with designations or relations remain.
2. Knowledge covers every hidden domain production has. Library draws,
   movement, partial reorders, grant reveals and hidden-hand attribution are
   done. A batch reducer applies each committed batch atomically with the
   observation cursor, and face-down cards disclose only to whoever controls
   or knows them
   ([library movement](recipient-observation-contract.md#library-movement-knowledge),
   [hand lineage](recipient-observation-contract.md#hidden-hand-lineage),
   [batch stream](recipient-observation-contract.md#committed-batch-stream),
   [face-down identities](recipient-observation-contract.md#face-down-identities)).
   Attributing a revealed face-down card to its hand departure is optional
   memory and remains open.
3. Future-turn references are defined as player-relative occurrences
   ([definition](recipient-engine-transition.md#future-turn-references)); implement
   the relative form when a producer first stores a future turn.
4. Continue transition Phases 3–5. Phase 3 has a fresh knowledge export
   that the accumulated stream refines and that recipients can resume from,
   and a knowledge checkpoint codec with a memory completeness marker
   ([fresh export](recipient-observation-contract.md#fresh-knowledge-export),
   [codec](recipient-checkpoint-envelopes.md#knowledge-checkpoint)). The
   graph now covers players and public zones, and a graph root constructor
   rebuilds a root that re-exports the same graph and continues like its
   source ([root construction](bot-state-coverage.md#graph-root-construction)).
   Effects with their retained card and ability sources, the priority
   window, the stack's spells and activated abilities, and retained combat
   rebuild in the root too. Hypotheses are sampled from knowledge, current
   rights and decklists, and every sample builds a root the recipient cannot
   tell apart ([sampling](bot-state-coverage.md#sampled-hypotheses-and-hidden-rights)).
   A random-game audit holds every accepted root to exact re-export
   ([audit](bot-state-coverage.md#random-game-root-audit)). Attachments
   rebuild from stored relation records. A first native belief search
   compares actions over sampled roots at stable decisions and returns an
   action the recipient can dispatch
   ([native search](bot-state-coverage.md#native-belief-search)).
   Triggered abilities on the stack and tokens rebuild too, and native
   roots have an information key over what their recipient sees. Pending
   decisions are searched by replaying the public actions since the last
   stable graph, and chosen actions dispatch to the live game. Native bots
   play complete games in closed loop
   ([matches](bot-state-coverage.md#native-closed-loop-matches)). The
   graph has a wire codec that reuses the production messages for shared
   families ([codec](recipient-checkpoint-envelopes.md#reference-graph)),
   and a recipient envelope carries it with knowledge and current rights
   under a negotiated header
   ([envelope](recipient-checkpoint-envelopes.md#envelope-codec)). A
   dedicated recipient search artifact loads that envelope and returns the
   native search's response bytes exactly
   ([portable search](recipient-checkpoint-envelopes.md#portable-search)).
   A head-to-head harness against the V8 bot and a puzzle harness over
   the 24 authored one-turn puzzles measure the search itself; the
   [search agent plan](bot-search-agent.md) records what they found and
   the steps that replace the V8 prototype search. The TypeScript host
   and worker for the recipient search ABI follow that plan's step 5.
   Browser integration and strength measurement (restart steps 3–4 below)
   follow Phase 5.

### Prior projection-cache fix

Actor-projection reuse now removes repeated view construction within each
immutable hypothetical position. Exact native reports are unchanged. Three
interleaved optimized runs against the frozen root-share inputs reduce median
spell-target search from 2,278 to 1,394 ms (39%) and spell-payment from 2,161 to
1,282 ms (41%). Both formerly failing WASM scenarios now pass: all 14
worker/session checks meet the unchanged 1,500 ms default. Cancellation,
unscored recovery and retained compatibility checks also pass. This is a local
fixture gate, not a latency guarantee for arbitrary boards or devices.

Evidence for this optimization is retained separately at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-context-cache-v1`.
All 24 native report comparisons and 72 portable comparisons pass. The combined
library suite passes 1,141 tests, including cache isolation across payment,
cancellation and actor changes. Workspace Clippy, architecture and formatting
pass. Broader deck admission and Adventure
integration remain unfinished; nothing is deployed.

### Prior root-budget fix

The frozen executable reproduces decision 428 with the same 1,367 nodes /
10,952 work and no scored root. The current candidate reserves initial-horizon
node/work shares for unvisited roots. An interrupted early candidate does not
prevent a later candidate from completing in every world. Exact reported scores,
shared reversible choices, total budgets and Game ABI stay unchanged; candidate
coverage and move choices under tight budgets may change.

The exact permitted observation is retained as a diagnostic expectation in
`fixtures/analysis/root-budget-428-observation.txt`. Its production regression
reconstructs both sampled worlds without authoritative state and now selects a
scored Pass at depth one, 686 nodes / 5,496 work. It still reports interruption
and incomplete coverage. The original captured fixture and 47 generic search
tests pass. The combined gate passes 1,140 library tests and six example
tests; workspace Clippy, architecture and formatting pass. A read-only
medium-reasoning review found no blocking accounting or score-validity issue. All 24 native fixtures pass. The optimized shuffled duel completes after 458
decisions with a Player 1 life-total win, zero unscored results, 87,554 nodes
and 1,552,008 rules-work units. This proves completion of this fixture, not
tactical improvement. All 72 native/WASM/TypeScript parity checks pass against the retained Game
ABI 10 host. Worker/session default deadlines remain 10/14 passing: spell-target
and spell-payment each time out in both wrappers at 1,500 ms, and all four
pass separate 10,000 ms diagnostic retries. Unscored rejection/recovery,
retained V3–V7 compatibility, V2 analysis and Game ABI 10 checks pass.

Current artifacts and complete results are retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-root-share-v1`.
The frozen checkpoint below remains historical evidence. No Adventure
deployment or tactical-strength improvement is claimed.

## Location and scope

- Worktree: `/Users/vishvananda/vizier-bot-public-analysis`
- Branch: `codex/bot-public-analysis`
- Source revision: local tag `bot-checkpoint-v8-2026-09-09`, on the pre-rebase
  history that built the frozen artifacts. The rebased branch carries the same
  change as `f9e3fd57d6caa5c85988188fb663e58bb9b3f7cd`.
- Durable evidence archive:
  `/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-v8-joint-v1`.
  It holds native/WASM binaries, complete fixture/result manifests, diagnostic
  captures, compiled TypeScript, source overrides and environment details.
  `previous-policy-v6/` preserves the prior candidate and failing-payment
  evidence; `retained-compatibility/` preserves older ABI modules and V2 inputs.

`build-manifest.json` pins the pre-commit base and exact build-time source
contents. `post-build-documentation.json` records the only later Rust change:
a one-line public comment clarifying common continuation exclusions; executable
code is unchanged. Final documentation is in the checkpoint commit.
`checkpoint.json` records that commit/tag, and `sha256-files.json` inventories
the durable evidence. Archived commands retain their original temporary paths;
substitute the corresponding durable paths when rerunning a check.

The implementation is restricted V8 (`DeclaredTargetedSpellsV1`), observation
schema 8, simulation ABI 6 and unchanged authoritative Game ABI 10. It creates
an independent production engine from viewer-permitted facts and authorized
unordered decklists, samples its own hidden hypotheses, searches, and prepares
ordinary host-validated actions. It includes declared inventories, opening/turn
choices, combat, own pending payments, hypothetical memory, fixed tap-damage
abilities, fixed targeted damage and ordinary countering. Admission checks
typed compiled definitions; it does not recognize mechanics by card names.

Native and portable hosts, worker/session cancellation, stale-result rejection
and typed dispatch-rejection diagnostics exist. **Adventure is not integrated;
its V4 heuristic remains active.** The prepared-command browser journal/render
bridge and optional policy/package selection remain design work. This is not
a feature-complete engine, shipped browser opponent or demonstrated stronger bot.

## Validation at the pause

The latest candidate adds shared reversible planning across sampled worlds to
avoid choosing incompatible target/payment/cancel continuations without new
information. Its real payment regression and 46 generic search tests pass.
The combined gate passes 1,138 library tests, six example tests and workspace
Clippy. The optimized release build passes and immutable candidate binaries are
frozen. A bounded read-only review found no correctness blocker; added memory
cost has not been measured.

All 24 fresh native fixtures, formatting, architecture, dependency-policy,
package-source and strict TypeScript checks also pass. Both WASM builds pass;
all 88 recorded runtime overrides match the native build at artifact freeze.

| Portable gate | Result |
|---|---|
| Complete native/WASM/TypeScript comparison | 72/72 pass: 24 wire, 24 dedicated WASM and 24 TypeScript host cases |
| Worker/session default 1,500 ms deadline | 10/14 pass; spell-target and spell-payment each fail worker and session checks with the deadline error |
| Explicit 10,000 ms diagnostic retries | All four failing-default cases pass; production deadline unchanged |
| Unscored rejection/recovery, session lifecycle, retained V3–V7 compatibility, V2 analysis and Game ABI 10 | Pass |

Native-to-portable checks compare complete reports and resulting host
checkpoints, separate instances, stale roots, bounded imports and selected
payment commitments. They exercise the dedicated module's 128 MiB memory
ceiling. This does not measure all supported-board peak memory or prove usable
browser latency; no Adventure integration or device verification is claimed.

The full shuffled duel **fails at decision 428, turn 16**, because no root
candidate finishes a scored horizon under the fixed search budget. It passes
both earlier payment failures and records no repeated-root captures. The
unscored result is rejected, without a silently selected fallback. The permitted
input is preserved in `duel-capture/decision-000428.txt`; the same compiled pack,
seed and command reproduce it. This is a known blocker to browser release, not
a completed duel. Across 428 searches there are 24 interruptions and one unscored
result. Instrumented search p50/p95/max is 59.848/3618.810/13884.264 ms. The
whole native diagnostic process reaches 25,452,544 bytes maximum resident size;
that does not establish a dedicated-WASM peak or a paired memory comparison.
The [performance record](bot-search-performance.md#shared-reversible-planning-checkpoint)
contains counters and measurement limits.

Earlier v6 completed a 396-decision duel whose harness left one grouped deck
unshuffled; that proves progress through a payment failure, not tactical quality.
The corrected shuffled run exposed the cast/pay/cancel loop addressed by this
candidate. Require shuffled starts for both players and a terminal result;
repetition stops and move caps do not count as completed games.

## Frozen WASM artifacts

| Module | SHA-256 | Raw bytes | gzip-9 bytes |
|---|---|---:|---:|
| Dedicated simulation | `7822137a0633d1eb78d777e3b6ed30034e6d4b3a1ffa38c0ab3e967e77def2f8` | 6,792,822 | 1,937,037 |
| Full Game | `c8f08760214203109879627e6f2ca4f16b4c9f68beed91c3e8a425f13ee38cf6` | 11,431,151 | 2,806,039 |

Environment: Rust 1.98.0, Node 26.0.0, macOS 26.3, Intel i7-9750H.
Exact tool strings are retained in `environment.json`.

## Exact Adventure coverage gap

**Zero of the eight complete current monster recipes is admitted by V8.** The
authoritative recipe list is Adventure's `src/content/revised-opponents.ts`.
These concrete blockers are examples within each unchanged recipe, not an
exhaustive unsupported-card list:

| Recipe ID | Mechanics still outside the restricted profile |
|---|---|
| `woodland-scout` | Giant Growth active effects; Ley Druid/Llanowar Elves mana; Wanderlust/Instill Energy aura and trigger/tracking behavior |
| `ford-sentinel` | Swords to Plowshares/Disenchant removal; Holy Strength/Holy Armor/Blessing attachments and pumps; Samite Healer prevention |
| `river-scout` | Dragon Engine paid pump; Unsummon/Hurkyl's Recall zone changes; Unstable Mutation aura/triggers; Drain Power mana |
| `keep-wolf` | Dragon Engine/Dragon Whelp paid abilities and tracking; Firebreathing/Burrowing auras; Uthden Troll regeneration |
| `moss-wolf` | Frozen Shade paid pump; regeneration; Unholy Strength/Weakness auras; Disk/Tome activations; Dark Ritual/Drain Life |
| `merfolk-shaman` | Lord of Atlantis continuous effects; Unsummon; Unstable Mutation and Crystal Rod triggers |
| `goblin-raider` | Goblin King continuous effects; Balloon Brigade paid ability; Fireball variable damage; Shatter and Firebreathing |
| `elementalist` | Unsummon and Fireball, despite its other V8-compatible damage/counter/creature mechanics |

Player starters are also generated from broader Revised content, including
mixed colors and mechanics beyond V8. Supporting only the enemy deck is
insufficient: admission covers both complete authorized inventories. Do not
remove cards from a recipe or silently invoke V4 to claim independent coverage.
The [recipient engine transition](recipient-engine-transition.md) now owns the
coverage path, reusing the [generic state](bot-generic-state.md) components.
The historical [active-effects design](bot-active-effects-profile.md) retains
production-owner references and effect/visibility regression requirements.

## Known limits

The [performance record](bot-search-performance.md) contains the measurements
and frozen evidence. Previous v6 optimized spell-target/payment medians were
about 2.6–2.8 seconds; these are not timings for the new candidate. Both cases
failed the default 1,500 ms worker/session deadline and passed separate 10,000 ms
diagnostic runs. Longer diagnostic deadlines do not establish usable browser
latency. Additional coupled-frontier memory cost and browser peak heap remain
unmeasured; retain bounded work and the dedicated-memory contract.

[Determinized minimax](bot-minimax.md#search-model-and-its-limits) still assumes
perfect-information continuations within each hypothetical world after committed
progress. Coupling reversible steps addresses the reproduced local planning
defect; it does not solve later strategy fusion, nonlocality or equilibrium
play. The evaluator is a simple material heuristic, policy action omissions are
explicit, and truncated/unscored results cannot be presented as complete search.

## Restart plan at the frozen checkpoint

This was the plan when V8 froze. Step 1 is complete (see the prior root-budget
fix). Generic coverage through the transition replaces step 2's recipe-by-recipe
work; unchanged monster and starter decks remain Phase 5 acceptance evidence.
Steps 3 and 4 follow transition Phase 5.

1. **Resolve the captured budget stop.** Start from the checkpoint tag and
   matching artifacts. Reproduce decision 428 at the recorded limits, attribute
   the runner's stop, and improve scored-root coverage and measured cost. Its
   ordered candidates are Cast then Pass; neither has a scored result. Faster
   execution alone cannot repair a deterministic search-limit failure. Preserve
   useful fresh-root cancellation, bounds and ordinary Game compatibility.
2. **Cover one complete monster recipe and player starters.** Choose the first
   actual recipe after an admission audit, implement its dependency closure
   through the one production model, and test complete shuffled duels from
   fresh permitted observations. Define and validate the starter combinations
   exposed by the experiment; keep the remaining eight-recipe/Revised goal.
3. **Integrate the browser.** Follow the hosted service's browser design:
   independent worker/WASM memory, decklist-only priors, trusted prepared-command
   commit/render and durable continuation replay, cancellation, pinned artifacts
   and optional selection. Distinguish pure restricted play from an explicitly
   selected minimax-plus-V4 fallback. Existing encounters retain their policy.
4. **Measure tactical strength and cost.** Paired seeds and seat swaps against
   V4 on held-out supported decks; report terminal outcomes, fallback/omission
   rates, planning loops, latency percentiles and memory. Completion alone is
   not evidence of improvement.

The [full engine plan](bot-simulation-engine-plan.md) remains the goal: broader
effects/layers, attachments, triggers/replacements, copying, mana and knowledge
semantics, durable browser integration, stronger hidden-information methods and
self-play/learned evaluation. Parking this candidate does not retire those tasks.

## Existing reproduction entry points

Run from the worktree, using one matching source/artifact candidate. These are
resume commands, not additional validation performed when writing this note:

```sh
CARGO_BUILD_JOBS=2 cargo test --locked -p vizier-magic -p vizier-magic-wire -p vizier-game-core --lib --quiet
CARGO_BUILD_JOBS=2 cargo test --locked -p vizier-magic --example bot_match
CARGO_BUILD_JOBS=2 cargo clippy --workspace --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo build --locked --release -p vizier-game-core --example simulation_fixture --example simulation_profile
CARGO_BUILD_JOBS=2 cargo build --locked --release -p vizier-magic --example bot_match
node scripts/check-simulation-fixture-matrix.mjs target/release/examples/simulation_fixture /tmp/vizier-bot-resume-native
target/release/examples/bot_match 3000 3 2 targeted-spells 1024
```

The matrix output directory must be new, with an existing parent. Record all
mode-specific file hashes and subprocess results. The [V8 profile](bot-targeted-spells-profile.md)
and performance record describe the fixture manifests and portable matrix.
Existing `scripts/check-simulation-wasm.mjs`, `check-simulation-host.mjs`,
`check-simulation-worker.mjs`, `check-simulation-session.mjs` and
`check-simulation-unscored-session.mjs` expose their required inputs in their
usage errors; pass matching V8 modules, freshly compiled TypeScript and the
corresponding fixtures. Preserve default-deadline failures separately from
diagnostic runs. Use `simulation_profile 5 FIXTURE_DIRECTORY` for repeated
native timing only after the matching optimized binary is frozen.
