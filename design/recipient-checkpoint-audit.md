# Recipient transition: checkpoint baseline audit

Status: active

Scope: in progress, 10 September 2026

Phase 0/1 evidence for [the transition plan](recipient-engine-transition.md).
Paths below are relative to `crates/`. No complete checkpoint or recipient-mode
admission is granted by this inventory. Card definitions and compiler paths are
outside the change scope.

## Existing internal boundary

`vizier-magic/src/game/mod.rs::MagicEngineRecord` has seven top-level fields.
`serialization_record`, wire `encode_checkpoint_bytes`, wire
`decode_checkpoint_bytes` and `from_serialization_record` have corresponding
construction/consumption paths for all seven:

| Field | Purpose and restore behavior |
|---|---|
| `initial_state` | Full starting state; validated, content checked and used as the production replay base. |
| `state` | Current full state; domain/content validation and equality with replayed state. |
| `idempotency` | Stored commands, resumes and outcomes; duplicate keys rejected; pending-outcome agreement checked. |
| `batches` | Full committed journal; decoded with match scope and replayed during restoration. |
| `in_flight` | Suspended action, stages, evaluation and private execution fences; validated after reconstruction. |
| `boundary_work` | Working state, accumulated events, trigger observations, stage and evaluation; scope/content/continuation validation. |
| `work_budget` | Scheduling configuration; legacy absent/zero wire value maps to default, subject to boundary validation. |

This is field-path coverage at the engine record boundary, not nested-field
completeness. Both current and initial state use `MagicStateRecord` and the
shared state codec. They include hidden inventory, order and RNG. The serialized
payload is privileged even where individual nested messages are named
`MagicStateSnapshot`; it must never be used as a recipient checkpoint.

Two findings affect implementation order:

1. Restore currently requires the embedded full journal and replays it to
   validate equality with saved current state. It is self-contained as a file,
   but not a compact no-history restore path. Preserve this audited restore;
   a compact trusted restore, if added, requires separately defined integrity,
   idempotency and continuation validation. Never remove replay verification
   just to improve bot startup time.
2. Restore rebuilds characteristic rules and the rules-text cache and selects
   `ExecutionMode::Checked`. Execution mode is not in the record. Treat mode as
   host execution policy and verify semantic continuation across modes; do not
   claim byte-identical runtime restoration. RNG and rule state are different:
   they must round-trip exactly in internal mode.

## Implemented boundary guard

`MagicEngine::serialization_record`, `MagicState::serialization_record` and
`encode_checkpoint_bytes` now destructure their source records exhaustively.
Adding a field requires an explicit serialization decision at these boundaries.
The four runtime exclusions are named: pinned pack, rebuilt characteristic rules,
execution mode and rules-text cache. Payload layout and restore semantics are
unchanged. Nested owner coverage remains outstanding.

## Nested coverage worklist

| Owner | Facts to trace through producers/readers and codec | Current evidence / next work |
|---|---|---|
| `vizier-magic/src/state/topology.rs::MagicStateRecord` | Header, participants, root/instances, components, owner bindings, directories, LKI, record schemas/directory, scheduler, revision, event/transaction/timestamp/trigger counters, RNG, chain hash and status | Every checkpoint encoder under the state record, including stored outcomes, is exhaustive with named accessor exclusions ([state codec](#state-codec-guard)). Compile-time coverage does not prove semantic completeness; consumer rows below still apply. |
| `GameInstanceState` and turn/combat owners | Teams, rings, authority, extra/skipped parts, attacks/blocks and retained damage history | Combat history is traced ([combat](#combat-history-traced-production-owners)). Multiplayer topology, turn grants and combat continue from bytes ([sweep](#continuation-sweep)). Skipped parts, extra phases and player-control authority have no production producer. |
| Object/effect/record owners | Base/copy representation, paid costs, six effect families, captures, duration/order, remembered references | Copies, paid costs, LKI, attachments, all six effect families and every duration continue exactly; all but next-step durations also from bytes ([sweep](#continuation-sweep)). Extension records have no production producer. Recipient mappings remain separate from authorization. |
| `InFlightAction` and evaluation | Committed versus pending costs, registers, selections, partially delivered groups, source departure and RNG checkpoint | Encoders are exhaustive and every stage, subject, purpose and proposal round-trips ([pending work](#pending-work-traced-production-owners)). Every stage that lacked checkpoint evidence now has a byte continuation, and text-word restore is fixed. Program-evaluation encoders are exhaustive with a variant matrix ([program evaluation](#program-evaluation-traced-production-owners)); every reachable variant has checkpoint evidence, progress-free damage is proven unpersistable and zone-move-then is pinned as unreachable by current content. |
| `BoundaryWork` | Safe published state versus staged working state, trigger queues and settlement cursor | Encoders are exhaustive; every stage and frame field round-trips and restore rejects the three transient stages. A subgame-return byte continuation restores at every parent-return yield. Evaluation work shares the program-evaluation guards and matrix. |
| Knowledge grants/region identity | Object/component/region rights, durations, inspection, identity epoch and order | Producers, retention, readers and codec are traced ([knowledge rights](#knowledge-rights-traced-production-owners)). Rights continue exactly from bytes, and identity rotation now revokes region grants. The record holds rights, not memory: fresh export of current rights and memory beyond shuffles remain recipient work. |

## Historical-fact ledger seed

These rows identify the required audit unit, not complete producer/reader proofs.
For every row, record the exact writer, future rule reader, expiry operation,
visibility owner, wire fields and positive/negative continuation fixtures before
marking it complete. Internal continuation for every row is covered by the
[continuation sweep](#continuation-sweep); the recipient obligations remain
Phase 2–3 work.

| Fact | Retention basis | Recipient construction obligation |
|---|---|---|
| Starting life and topology | Match/game lifetime; child game creation may query original values | Preserve original versus current values and parent scope. |
| Turn usage and combat history | Rules-defined turn/step/combat epoch, including past participants | Never reconstruct from visible cards/phase alone; retain became-blocked and prior damage-step facts. |
| Paid choices and source LKI | While stack/continuation/effect references them | Preserve values and occurrence/incarnation relationships; no repayment or ETB replay. |
| Effects, shields and delayed work | Explicit durations, consumption and retained source links | Include permitted operands and unresolved hidden constraints; source removal does not imply expiry. |
| Knowledge rights | Rule-defined grants and expiry | Fresh snapshots must honor current inspection rights. |
| Remembered observations | Bot knowledge updates; forget correlations only when warranted | Optional in fresh checkpoints; replay refines uncertainty, never repairs absent public rules context. |
| RNG and private allocator state | Exact internal continuation | Exclude from recipient serialization; independently seed hypothetical branches. |

### Combat history: traced production owners

Paths here are under `vizier-magic/src/` unless prefixed with `wire/` for
`vizier-magic-wire/src/wire/`. This row-level audit covers retained combat facts,
not every continuation or the full recipient reconstruction boundary.

| Fact | Producer and retention | Future reader | Codec and evidence |
|---|---|---|---|
| Became blocked, including when no blocker remains | `game/combat.rs` blocker declaration assigns `BlockStatus::BecameBlocked` with the cause event; `state/transition_apply.rs::update_combat` removes departed blocking pairs without clearing the surviving attacker's status. Effects that explicitly change blocked status have separate owners in `game/combat_effect.rs` and `game/combat_reassignment.rs`. | `game/combat_resolution.rs` uses status to decide defender damage and assignment choices, independently of current blocker count. | `wire/topology_combat.rs` requires the block-status variant and retains its event. `combat_loss_tests` exercises departure and retained status; the complete combat codec fixture contains both variants. |
| Which incarnations blocked this attacker during this combat | `CombatState::record_blockers` accumulates a set. `state/transition_apply.rs::update_combat` replaces a retired live blocker with its LKI reference. Removing a current blocking pair does not erase the set. | `game/query_context_runtime.rs::object_was_blocked_only_by_this_combat` checks the complete set and compares incarnations. | `wire/topology_combat.rs` encodes sorted references and rejects duplicate, unsorted, invalid and over-bound histories. `game/combat_history_tests.rs` checks two blockers, one removed then retired, checkpoint restore, the post-restore selector and replay. `wire/state_tests.rs` checks malformed encoding, hash participation and missing participation. |
| Participation in the first combat-damage step | `game/combat.rs` records non-first-strikers when entering damage and carries that list into the regular step. Departed objects are removed by `state/transition_apply.rs::update_combat`. | `game/combat_resolution.rs::combat_damage_sources` combines retained first-step facts with current double strike; it does not simply re-query current first strike. | `wire/topology_combat.rs` encodes step kind, first-step occurrence, non-strikers and assignments. `wire/state_tests.rs` round-trips complete combat. The native checkpoint continuation fixture in `game/combat_checkpoint_tests.rs` covers losing first strike, gaining first strike and gaining double strike between steps, comparing subsequent events, state and projection with uninterrupted execution. |
| Current assignments and declared versus current defender | Combat declarations/resolution retain original declaration, current target and damage divisions separately; zone transitions update live recipients and retained references. Combat scope is removed/replaced through `game/turn.rs` combat-change events. | Damage assignment and resolution use their corresponding retained fields. | Encoder/decoder pairs exist for combat, attacker, blocker, damage step, damage assignment and division. These encoders now destructure every source field without a rest pattern; future additions require an explicit encoding decision. |

The encoding guards add no allocations or scans and preserve the wire layout.
The recipient importer must map retained event/incarnation references through
the semantic closure rather than copy private IDs. Existing limited simulation
damage-root construction rebuilds blocker history from current pairs and
initializes first-step data as absent;
it therefore cannot establish generic recipient combat admission. The complete
internal codec is not evidence that the recipient projection already carries
these facts. LKI visibility and a byte-codec continuation fixture for changing keywords remain
explicit follow-up work; the native serialization-record continuation is covered.

Shared combat structures now parameterize five identity roles with authoritative
defaults. `state/entity_combat_mapping.rs` maps those same production structures
through a caller-owned binding table. Exhaustive field binding retains declaration
provenance, current defender, block status, historical blockers, bands, first-step
participation and damage division order. A collision between distinct historical
blocker references rejects instead of silently shrinking the set. Mapping leaves
the source unchanged; callers must stage any mutable identity registry separately.

This is a shared representation and mapping operation, not yet recipient combat
export or import. It does not establish visibility of LKI, allocate recipient
anchors, validate aggregate root bounds or install reconstructed combat. Existing
authoritative defaults and wire layouts are unchanged. It adds no work to command
execution; mapping performs bounded-by-input output construction when invoked.

Combat mapping validation: both focused tests passed, covering identity-role
visitation, round trip, missing bindings, history collisions and absent fields.
All 1,309 library tests passed (1,026 MTG, 249 wire, 34 core). Final Clippy,
architecture and formatting passed; focused tests were rerun after lint-only
edits. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-combat-mapping-v1`.

Combat guard validation: 1,306 library tests passed (1,023 MTG, 249 wire,
34 core), including the strengthened restored-selector assertion. The focused
blocker-history codec test passed after the import-order lint correction.
Final Clippy, architecture and formatting checks passed. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-combat-checkpoint-v1`.

Changing-keyword continuation validation: the focused native checkpoint test
passed all three scenarios. All 1,307 library tests passed (1,024 MTG, 249 wire,
34 core), as did Clippy, architecture and formatting. No production runtime or
card-rule code changed. Final logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-strike-checkpoint-v1`.

### Pending work: traced production owners

Pending work is the suspended `InFlightAction` and resumable `BoundaryWork` in
`MagicEngineRecord`. `game/command.rs::submit_once` routes each answer to the
stage owner below, which constructs and consumes that stage's progress. Restore
checks the record through `game/actions_in_flight_validation.rs` from
`MagicEngine::from_serialization_record`. `wire/checkpoint_in_flight.rs` and
`wire/checkpoint_boundary.rs` now destructure every source field, nested
progress/selection record, command metadata and observed trigger without a rest
pattern. `encode_command_meta` names `origin` as an explicit exclusion: the
in-flight, boundary and stored-command records each encode it as a sibling.
Shared records keep their own codec owners: stack choices, events, typed values,
copy/designation state and program evaluation (`wire/evaluation*.rs`).

The byte-level record is unchanged. Before and after this guard, the encoders
produce identical bytes for every matrix fixture and a full checkpoint (21,084
bytes). `wire/checkpoint_pending_work_matrix_tests.rs` names each variant of
the stage, subject, player-choice purpose, replacement proposal and boundary
stage enums without a wildcard. It round-trips populated fixtures for all of them,
so a new variant fails to compile until named and fails the test until covered.
Injected omissions of a nested selection field, a boundary frame field or one
fixture each fail it.

Engine checkpoints below were traced by instrumenting
`MagicEngine::from_serialization_record` (native) and `encode_checkpoint_bytes`
(wire) across the MTG, wire and game-core library suites; counts are distinct
tests that checkpoint while that stage is pending.

| Stage | Stage owner | Native / wire tests |
|---|---|---|
| `EntryValues` | `game/entry_values.rs`, `game/in_flight_entry_values.rs` | 10 / 2 |
| `TriggerOrder` | `game/trigger_order.rs` | 7 / 1 |
| `Modes` | `game/mode.rs` | 1 / 1 |
| `Variables` | `game/variable.rs` | 18 / 1 |
| `Targets` | `game/in_flight_target.rs` | 13 / 2 |
| `ObjectChoice` | `game/object_choice.rs`, resolution-evaluation choices | 49 / 30 |
| `PlayerChoice` | `game/player_choice.rs`, `game/resolution_number_player.rs` | 5 / 0 (byte continuation below) |
| `TapStateChoice` | `game/tap_state_choice.rs`, `game/in_flight_optional_untap.rs` | 3 / 1 |
| `TextWordChoice` | `game/text_word_choice.rs` | 0 / 0 (restore fixed below) |
| `ManaAbilityChoice` | `game/forced_mana_transfer.rs` | 0 / 0 (byte continuation below) |
| `DamageOrder` | `game/damage_order.rs` | 17 / 17 |
| `ReplacementChoice` | `game/in_flight_replacement.rs`, `game/skip_replacement.rs` | 15 / 7 |
| `ObjectGroupChoice` | `game/mulligan_choice.rs`, `game/hand_size.rs`, `game/forced_sacrifice.rs` | 27 / 17 |
| `ComponentChoice` | `game/outside_game_replacement.rs` | 8 / 5 |
| `DiscardPlacementChoice` | `game/discard_replacement.rs` | 31 / 28 |
| `Payment` | `game/payment.rs`, `game/additional_cost.rs` | 23 / 7 |

`game/command_boundary.rs` persists boundary work only at `StateBasedActions`
(10 / 3), `SubgameReturn` (7 / 0, byte continuation below) and `Evaluation`
(46 / 45). Trigger
collection, trigger placement and priority grants finish inside one slice; they
stay in the codec and hash profile for stable numbering, and restore rejects
them as invalid boundary work.

The first text-word continuation test exposed a restore defect.
`valid_resolution_spell_subject` in `game/actions_in_flight_validation.rs` had no
text-word arm and fell through a wildcard. Every checkpoint suspended at a
text-word choice therefore failed restore with `InvalidInFlightCast`, both
natively and from bytes, although the stage check already verified the exact
choice. The subject check now accepts the current text-word choice and names
each remaining stage instead of using a wildcard.
`text_word_tests::pending_text_word_choice_restores_from_its_serialization_record`
and `wire/checkpoint_stage_continuation_tests.rs` cover native and byte
continuation. Both fail on the previous validator with `InvalidInFlightCast`.

Text-word restore validation: all 1,344 library tests passed (1,052 MTG,
258 wire, 34 core). Workspace Clippy, architecture and formatting passed, and
both tests are accepted in the canonical selection. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-text-word-restore-v1`.

Forced mana-ability choices (Drain Power against a dual land, after real land
drops) and opponent-chooser player choices (a three-player split-damage
activation) also resume from checkpoint bytes identically, including the chosen
opponent's later answer. Neither needed an engine change. All 1,346 library
tests passed (1,052 MTG, 260 wire, 34 core), with workspace Clippy,
architecture and formatting. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-stage-continuation-v1`.

A Shahrazad subgame reached through real land drops and a cast now checkpoints
its parent return through bytes at every yielded slice with a one-iteration
budget. Each restored engine produces the same next slice and record, ending in
the same committed return. All 1,347 library tests passed (1,052 MTG, 261
wire, 34 core), with workspace Clippy, architecture and formatting. Logs are
retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-subgame-return-continuation-v1`.

Remaining pending-work evidence is the untraced program-evaluation variants
below. Trace counts are library-suite evidence, not a reachability proof. The
guards add no runtime work.

### Program evaluation: traced production owners

`ProgramEvaluation` rides in a suspended in-flight action; `EvaluationWork`
wraps one inside resumable boundary work. `state/evaluation.rs` owns the
continuation, register file, evaluator state, cursor, frames, groups and
requests; `state/evaluation_damage.rs` owns damage prevention progress and
`state/evaluated_proposal.rs` owns grouped proposals. The interpreter in
`game/evaluator*.rs` and `game/resolution_evaluation*.rs` produces and consumes
them. `wire/evaluation*.rs` now destructures every one of those records,
including block steps, iterations, damage instructions, outcomes, draws and
discards, without a rest pattern. Enum encoders were already exhaustive. The
encoders produce identical bytes before and after for a populated bound
evaluation and work record (1,443 bytes).

`wire/evaluation_matrix_tests.rs` names every value, duration, branch, group,
proposal, request, source choice, source filter, draw observation, damage
remainder and interception variant without a wildcard. It round-trips one
populated `ProgramEvaluation` and `EvaluationWork` holding all of them, using the
shared `wire/variant_coverage.rs` macro. `DamageBatch` forms only when a
simultaneous group completes; the group decoder and continuation validation
reject it inside either group kind, and the matrix proves that rejection.
Injected omissions of work credit, the failed flag or one source-choice fixture
each fail it.

Tracing the same library suites (native / wire tests) found requests: damage
with prevention progress (16 / 16), draw (16 / 13), discard (7 / 6) and source
choices for prevention (16 / 16), life gain (2 / 2) and reflection (1 / 1).
Frames carried simultaneous groups (4 / 4) and then, else and iteration branches
(1 / 1, 1 / 1, 16 / 15). No engine checkpoint carried a zone-move-then group or
branch, a redirection or unblocked-combat source choice, or a damage request
without prevention progress. Those need engine-flow evidence before the
evaluation rows can close.

Jade Monolith's redirection and Forcefield's unblocked-combat prevention now
resume from checkpoint bytes. `wire/checkpoint_evaluation_continuation_tests.rs`
reaches each through real casts, activations and, for Forcefield, an unblocked
attack. A resolution commits its start and then suspends for the ability's
controller, so these tests read the pending decision from the engine rather than
the passing player's outcome. After restore, both engines apply the chosen
source identically through the redirected ping or the combat damage shield. All
1,351 library tests passed (1,052 MTG, 265 wire, 34 core), with workspace
Clippy, architecture and formatting. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-source-choice-continuation-v1`.

A damage request without prevention progress is never persisted, so it gets a
rejection proof instead of a resume. `game/resolution_evaluation_damage.rs`
suspends a damage choice only after recording progress, and restore rejects the
choice without it. `game/resolution_evaluation_work.rs` requires evaluation work
to carry no pending request at all. Starting from real checkpoints,
`damage_choice_restore_requires_prevention_progress` strips the progress and
refreshes the in-flight fence, and restore fails with `InvalidInFlightCursor`.
`evaluated_work_rejects_corrupt_credit_program_position_and_owner` now also
injects a damage request into work and requires restore to reject it.
`InFlightAction::refresh_hash` is exposed as a hidden test hook, matching
`EvaluationWork::calculate_hash`; restore still validates every field. All
1,352 library tests passed (1,052 MTG, 266 wire, 34 core), with workspace
Clippy, architecture and formatting. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-damage-progress-rejection-v1`.

Zone-move-then groups are not reachable in a checkpoint with current content.
Only the ante template lowers to `MoveSourceThen`, through
`compiler_ante.rs` and `compiler_resolution_movement.rs`.
`game/resolution_evaluation.rs::handles` sends only programs that need
revealed or chosen draws and discards, chosen-source shields or unblocked-combat
prevention to the resumable interpreter, and that program needs none of them.
`ante_zone_move_then_resolves_without_persisting_a_group` pins this: with a
one-iteration budget, a real ante ability resolves in one committed step,
leaves no pending work and still applies its deferred block. Pauses inside the
group remain covered by the evaluator
(`work_pauses_inside_groups_do_not_emit_partial_results`) and by codec plus
program validation (`partial_groups_round_trip_with_owned_loop_positions`).
Content that routes such a block through the resumable interpreter must add a
byte continuation. All 1,353 library tests passed (1,052 MTG, 267 wire,
34 core), with workspace Clippy, architecture and formatting. Logs are retained
under `/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-zone-move-then-guard-v1`.

Program-evaluation validation: both matrix tests and all 1,349 library tests
passed (1,052 MTG, 263 wire, 34 core). Workspace Clippy, architecture and
formatting passed, and both tests are accepted in the canonical selection.
Encoded bytes, the evaluation trace and logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-program-evaluation-v1`.

Pending-work guard validation: the three matrix tests and all 1,342 library
tests passed (1,051 MTG, 257 wire, 34 core). Workspace Clippy, architecture and
formatting passed, and the three tests are accepted in the canonical selection.
Encoded bytes, the stage trace and logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-pending-work-checkpoint-v1`.

### State codec guard

Checkpoint decoders already build every record with full struct literals; only
client-view decoding uses struct-update defaults. The encoders are the open
side, so `wire/state.rs`, `wire/topology_*.rs`, `wire/state_game_history.rs`
and `wire/execution.rs` now destructure the state record, header, instances,
participants, suspended parents, players, teams, regions, containers, turn
usage, opening hands, flows, pending triggers, the scheduler, turn machine and
grants, retired histories and transactions, decisions, continuations and
proposals. Three exclusions are named: `root_game` duplicates the header, the
four entity directories are encoded through the flattened entity and record
views, and retired record payloads travel in that same flat record list.
`RngSnapshot` has private fields and keeps its accessor encoder.

The object group follows the same rule. `wire/object.rs`,
`wire/object_components.rs`, `wire/object_cost.rs`, `wire/common.rs` and
`wire/record.rs` destructure objects, card-like and copy state, copiable values,
damage, permanents, spells, stack abilities, object provenance, card components,
owner bindings, mana, relations, LKI, characteristics, stack choices, locked
costs with their alternatives, components, adjustments and minimums, payments,
locations, event provenance, designations, faces, type lines, record schemas,
field schemas and extension records. Element closures for target groups, divisions, payments,
relation snapshots and retired regions and flows destructure their parameter in
the closure pattern. No object field needed an exclusion.

Effects and knowledge follow. `wire/effect.rs` destructures effect state,
continuous effects, part-affected sets, layer parts, replacement, prevention,
rule-query, delayed-trigger and scheduled effects. `wire/knowledge.rs`
destructures the per-viewer grant lists and every controlled-player, object,
component and region grant, including the region identity epoch. Duration turn
references destructure in their match arms. No field needed an exclusion.

The journal is the third group. `wire/event.rs`, `wire/event_encode.rs` and
`wire/event_decode.rs` destructure committed batches and events, zone batches,
transitions, successors and positions, relation and record transitions, region
shuffles, reorders and random selections, random outcomes and draws, and damage
events with their source assignments and prevention results. Event kinds route
some variants to sub-encoders with `{ .. }`; each sub-encoder arm names every
field, so only the dispatch is elided.

Stored outcomes close the state codec. `wire/checkpoint_pending.rs`,
`wire/checkpoint_stored.rs` and `wire/checkpoint.rs` destructure all fourteen
pending decisions and their replacement, damage-interception and mana-ability
elements, stored outcomes and resumes, work yields, and the target, variable,
block, attack-band and combat-damage selections of stored commands. A stored
outcome's own metadata is destructured, but its actor and command id are encoded
from the idempotency key they were stored under. Debug builds assert that they
match. The remaining accessor encoders are named: `EntityId` and `ObjectId`
carry a private phantom marker beside the encoded slot and generation, and
`RngSnapshot` has private fields. Client-view, projection and analysis encoders
are outside the checkpoint and not covered.

Byte evidence uses a corpus rather than fixtures. Temporarily instrumenting
`encode_checkpoint_bytes` in the wire and game-core library suites records a
digest for every checkpoint encoded: 1,814 across 122 tests. After each guard
the corpus is identical to the pre-guard baseline. All 1,353 library tests passed
(1,052 MTG, 267 wire, 34 core), with workspace Clippy, architecture and
formatting. Digests and logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-state-codec-guard-v1`,
`2026-09-10-state-codec-guard-objects-v1`,
`2026-09-10-state-codec-guard-effects-v1`,
`2026-09-10-state-codec-guard-events-v1` and
`2026-09-10-state-codec-guard-stored-v1`.

### Knowledge rights: traced production owners

Each viewer's `ViewerKnowledge` holds four grant lists. Every grant is a current
right with a duration; none is a record of an earlier observation.

| Fact | Producer and retention | Future reader | Codec and evidence |
|---|---|---|---|
| Object identity and position rights | `game/knowledge.rs` builds `ObjectKnowledgeGranted` for hand inspection (`game/resolve_core_action.rs`), trigger and draw reveals (`game/triggers_core_action.rs`, `game/command.rs`), staged spell choices, library top reorder, face-down casts, permanent resolution moves and controlled play. Mulligan bottom placement grants position-only facts (`game/mulligan_choice.rs`). Every production grant is permanent. `state/transition_apply.rs::update_knowledge` removes a grant when its object leaves; region shuffles and chosen reorders remove grants on the moved objects. | `game/projection_knowledge.rs::object_knowledge`, `game/projection_zones.rs` visible region objects and `game/projection_simulation_knowledge.rs` bot admission. Each requires an active duration. | `wire/knowledge.rs` destructures every grant. `wire/checkpoint_knowledge_continuation_tests.rs` restores from bytes after a kept reorder, then compares both engines, state, journal and both projections through a draw that ends one right and a shuffle that ends the rest. |
| Controlled-player rights | `state/build.rs` grants each player permanent knowledge of itself at game creation; nothing else produces them. A departed source is rewritten to its LKI. | `RulesQuery::has_controlled_player_knowledge`. | Round trip and hash in `wire/state_tests.rs`. |
| Component rights | No production producer. Readers and validation accept them. | `object_knowledge` and simulation admission. | Codec, validation and hash tests in `wire/state_tests.rs`, `state/transition_tests.rs` and `analysis/simulation_knowledge_tests.rs`. |
| Region rights and identity epoch | No production grant producer. Region epochs rotate only when `state/event.rs` applies a shuffle or reorder (`game/shuffle.rs`, `game/library_top_reorder.rs`); container epochs never rotate. Validation rejects a region-level grant whose epoch differs from its region's, and readers ignore one. Rotation now revokes region-level grants on the rotated region; container grants follow their container's epoch. | `projection_zones`, `projection_simulation_knowledge` and `projection_simulation`. Display handles and lineages also rotate with the epoch. | `game/knowledge_epoch_tests.rs` installs a region grant, shuffles and restores. Before the revocation the shuffle faulted the game with `EventApply`, because the stale grant failed post-apply validation. |
| Grant identity and order | `next_knowledge_id` allocates one past the largest ID across the active game's four lists; lists keep append order. | Validation requires unique IDs, a creation time no later than the next timestamp and at most 65,536 grants per viewer. | The codec preserves list order and restore validation rejects duplicates. |

The internal record therefore carries rights, not memory. After the shuffle in
the continuation test, neither engine retains which cards the caster saw.
Remembered observations can come only from the permitted observation stream, and
a fresh recipient export can derive only current rights. The zone knowledge
component already keeps membership through randomization; exporting current
rights into it and accumulating memory beyond shuffles remain recipient work.

Mutation checks confirm the evidence: keeping a departed object's grant, keeping
grants on shuffled objects or keeping a rotated region grant each fails a test.
All 1,814 earlier corpus checkpoints are byte-identical; the continuation test
adds six. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-knowledge-rights-v1`.

### Continuation sweep

The per-owner fixtures above prove selected boundaries. To cover the whole
suite, temporary instrumentation wrapped `submit_tracked` and
`resume_work_tracked`. Before every call it restored a shadow engine from the
current record, ran the same call on both engines, and compared the outcome and
the complete serialization record. In the MTG suite the shadow restored natively;
in the wire and game-core suites it restored from checkpoint bytes wherever the
checkpoint test helper had registered encode and decode.

Engines were tracked by address and record. A test that mutates engine state
outside tracked commands is correctly rejected by replay verification, so those
engines were classified as dirty. So were roots first seen with state that tracked commands did not produce, such
as analysis hypothetical roots and engines mutated after a move.

| Result | Count |
|---|---:|
| Boundaries that continued identically | 18,566 in 697 tests |
| Of which restored from checkpoint bytes | 4,703 in 118 tests |
| Restore failures on cleanly produced engines | 0 |
| Rejected restores of dirty or constructed engines | 9,120 |

Every in-flight stage and all three persisted boundary stages appear among the
verified boundaries. Byte evidence covers combat, multiplayer topology, turn
grants, copies, counters, LKI, paid costs, attachments, knowledge grants, subgames,
departed players, all six effect families and every duration except next-step.
Four byte fixtures in `wire/checkpoint_family_continuation_tests.rs` supplied the
families that had only native evidence. Those fixtures cover an extra turn,
end-of-combat work, and source-bound durations with an attachment. The fourth
is a scheduled linked return.

Remaining limits are explicit:

- **Native only:** next-step durations, player counters, player designations
  and failed draws. Each has native continuation evidence and a codec
  round-trip fixture. Next-step durations come only from typed or triggered
  content that the byte fixtures cannot yet drive.
- **No production producer:** skipped turn parts, extra phases, player-control
  decision authority, game designations and extension records. They are
  validated, hashed and round-tripped, but nothing in current content
  creates them.
- **Out of scope:** analysis hypothetical roots are constructed positions, not
  authoritative checkpoints. Their internal restore is not claimed.

The instrumentation, patches, logs and family matrix are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-continuation-sweep-v1`.

## Native combat graph integration

Native graph schema 15 exports current combat through the shared mapper. Object
references reuse the existing recipient graph, event anchors share payment/damage
ordering, and local band names follow the public attack declaration vector.
The selected combat receives a graph-local identity, never its private transaction
number. Existing public object validation runs before combat export.

The source adapter does not allocate historical snapshot handles while
traversing `blockers_seen`: that set is ordered by private IDs. Since 12
September 2026 a departed combatant the combat still names, a dead blocker or a
killed damage recipient, is bound before the combat is mapped, in an order made
of public facts alone: the event at which it left, its battlefield timestamp,
its controller and its card, with the private id last as a tie-break only
between publicly indistinguishable objects. The handles therefore survive any
permutation of the private allocator, under the same visibility check as a
stack reference. Before that rule an unbound departed blocker rejected the
graph, which refused every fresh checkpoint at the damage-step priority after
a trade, where the browser host takes the search opponent's checkpoints.

Export checks combat row and aggregate edge bounds before mapping. It reuses
existing graph budgets, does not replay history and is not called by ordinary
command execution. The first-strike continuation fixture checks mapped history
and graph equality after native restore. The departed-blocker fixture checks
explicit rejection of an unbound historical identity. Full recipient combat
installation and byte-codec continuation evidence remain outstanding.

Native combat export validation: the focused first-strike test and all 1,309
library tests passed (1,026 MTG, 249 wire, 34 core), including unbound retired
blocker rejection and schema-version enforcement. Clippy, architecture and
formatting passed. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-semantic-combat-v1`.

## Combat baseline construction

`SemanticSetup::initialize_combat` installs native turn, priority and combat facts
after local objects, effects and historical anchors have been constructed. The
ordinary `CombatChanged` reducer continues to reject invented blocker history.
Initialization instead validates the complete candidate through `ValidateDomain`,
restores the three moved fields on rejection and poisons the construction. It
refuses an existing combat and consumes one setup-capacity unit. Shared combat
limits apply through the state validator. No whole-engine clone is needed for
this update, and no live command path calls it.

`MagicEngine::with_initial_combat` exposes this native finishing step for a fresh,
independently owned seed whose other dependencies are already installed. It
retains the existing setup freshness check and whole-root settlement before
returning an engine. It does not decode recipient observations, bind source IDs,
or permit rewriting an ongoing game. A future complete root coordinator must
perform those earlier steps and stage all dependencies before initialization.

Combat initialization validation: four initial focused cases passed after fixing
the fixture to use an existing event anchor. The final six cases cover retained
history and regular-damage continuation, ordinary reducer rejection, atomic
rollback, capacity, overwrite rejection and successful fresh-engine finishing.
All 1,315 library tests passed (1,032 MTG, 249 wire, 34 core), as did final Clippy,
architecture and formatting. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-combat-initialization-v1`.

## Turn representation and native export

Shared `TurnMachineState`, `TurnGrant`, `PhaseGrant` and `ScheduledPart` now allow
recipient-local identity types while retaining authoritative defaults. The
exhaustive mapper in `state/entity_turn_mapping.rs` preserves departed-player
status, normal-turn position, ordinal/step/cleanup facts, ordered queues, optional
sources and skipped parts. Collapsing distinct skipped turn identities rejects.
The same mapper can reconstruct native identities through independently owned
bindings; it does not consume grants or advance the turn.

Native graph schema 16 includes the current turn, sharing existing turn/time
anchors and object-reference closure. Queue sources are visited in their stored
semantic order. Aggregate schedule entries are bounded before mapping. Source
visibility and existing history bounds remain enforced. Future turn references
beyond the current history owner's admitted range still reject. Their relative
occurrence semantics are now defined
([future-turn references](recipient-engine-transition.md#future-turn-references)).
No production state stores a future turn yet, so the rejection is the right
behavior until a producer needs the relative form.

The initializer's conditional-duration index was also reviewed: it records effect
candidate IDs, not cached turn-dependent truth values. Replacing turn facts does
not require rebuilding that index. Shared state validation still checks it before
accepting the constructed baseline. No ordinary command path invokes these new
mapping/export operations and no card-rule definitions changed.

Turn mapping/export validation: the focused mapping test and all 1,317 library
tests passed (1,034 MTG, 249 wire, 34 core). Coverage includes ordered grants,
optional/shared sources, shared timestamps, skipped-part collisions, failed
bindings, departure state, native graph integration and schema enforcement.
Clippy, architecture and formatting passed. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-turn-mapping-v1`.

## Baseline validation

Focused command: `cargo test --locked -p vizier-magic-wire --lib checkpoint --quiet`.
Output: `/tmp/vizier-recipient-checkpoint-baseline.log`. Terminal exit 0:
110 passed, 0 failed, 139 filtered out; test execution 5.43 seconds.

Inspected tests include `checkpoint_mulligan_tests` (shuffle, choices, duplicate
commands and replay), `checkpoint_restore_tests` (resumable settlement and frozen
header mismatches), and the registered source-departure, evaluation, ordered-zone,
object-payment and trigger-order test owners. Passing this selection establishes
existing regression coverage, not the all-fields/all-boundaries exit gate.

Next: complete nested history/continuation ledger; establish observation envelope
and required-versus-optional fact semantics; extend tests at uncovered production
owners. No new checkpoint format should be declared complete before that audit.

## Observation boundary follow-up

`game/viewer.rs::ViewerProjection` is a server-side connection identity map,
not serializable recipient knowledge. It holds raw object-to-handle mappings,
lineage mappings, seen sets and region identity epochs. `begin_projection`
rotates handles when epoch boundaries change; `finish_projection` removes unseen
object handles. The convenience `MagicEngine::project` creates a fresh context.

The observation stream must use a persistent source projection context and
explicitly translate identity/forgetting transitions. It must not serialize
`ViewerProjection` into the recipient checkpoint or treat disappearance from a
current view as proof that a remembered card ceased to exist. Audit lineage and
region rotation behavior for observation continuity separately from UI animation
needs. This identifies the Phase 2 owning seam; it does not establish a leak or
certify the existing display projection as a sufficient observation stream.

## Boundary guard validation

Library gates: 1,288 tests passed (1,005 MTG, 249 wire, 34 core). Workspace
Clippy, card-scale architecture and format checks exited 0. The initial Clippy
run caught invalid lifecycle labels in new design documents; corrected labels
passed the rerun. Evidence is retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-checkpoint-exhaustive-v1`.
These gates validate the current worktree, including the earlier pending
effect-capture changes; they do not certify full recipient reconstruction.

## Revoking stale display identity correlations

The Phase 2 seam audit found that `ViewerProjection::rotate` revoked handles
but preserved its slot-to-lineage map; `finish_projection` also kept lineages for
objects absent from the visible projection. A later disclosure could therefore
recover an old correlation by private arena slot. Both paths now revoke the
lineage mapping, without resetting its allocation counter. A visible zone
change between complete projections still preserves lineage.

Focused tests distinguish identity-epoch rotation, disappearance/reappearance,
and uninterrupted visible zone changes. This closes these two retention paths;
it is not a complete event-level proof of permitted identity continuity. Future
observation work must audit multiple moves between projections, explicit public
tracking through hidden zones and historical-source presentation. Optional
memory must not be implemented by retaining private slot links.

Lineage validation: all eight viewer tests passed, followed by 1,291 library
tests (1,008 MTG, 249 wire, 34 core), workspace Clippy, architecture and format
gates, all terminal exit 0. Evidence is retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-recipient-lineage-v1`.

## Projection cleanup allocation follow-up

The initial lineage fix rebuilt a temporary `BTreeSet` of visible slots on every
projection. Cleanup now merges sorted object and lineage keys without that set.
`ObjectId` ordering in `vizier-core/src/arena.rs` is slot before generation;
lineage keys use the same slot ordering. A generated reference test compares
complete projection contexts against the previous set implementation for all
256 visibility subsets of eight sparse slots, including multiple generations,
zero and maximum slots, empty visibility and complete visibility.

Five interleaved optimized standalone baseline/candidate runs each perform 2,000
identity projection cycles at each size. Copied immutable production viewer
sources are used with minimal identity stubs matching the inspected ordering;
this measures identity bookkeeping, not a full rules projection. The same
harness instruments allocator calls for both variants. No Cargo workload ran
during these comparisons.

| Visible identities | Baseline median ms | Merge median ms | Baseline allocations | Merge allocations |
|---|---:|---:|---:|---:|
| 32 | 5.859 | 4.459 | 20,000 | 10,000 |
| 256 | 104.958 | 80.370 | 136,000 | 84,000 |
| 2,048 | 1,144.112 | 892.193 | 1,062,000 | 680,000 |

Times and allocation counts cover all 2,000 cycles. Timing and structural
allocation counts agree on the improvement for this component. These local
microbenchmarks do not establish the spec's end-to-end CPU/heap, p95/p99, replay
or portable gates; no target or budget is changed. Sources, binaries, compiler
version and raw interleaved results are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-lineage-merge-v1`.

Merge validation: nine focused tests and 1,292 library tests passed (1,009 MTG,
249 wire, 34 core); workspace Clippy, architecture and format gates exited 0.
The evidence directory above includes their terminal logs.
