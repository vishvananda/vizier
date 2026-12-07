# Card and engine consolidation

Status: implemented

Updated: 2026-09-15

This plan records the September 14 audit of card support in the compiler,
runtime and evidence layers and proposes the consolidations it justifies. It
continues the [card-scale cleanup](card-scale-cleanup.md); it does not reopen
that plan's decisions. The pipeline and documentation findings are in the
[card pipeline consolidation plan](card-pipeline-consolidation.md).

## Position after the card-scale cleanup

The cleanup retired every native card path. Unlimited publishes 292 parsed
definitions and zero native operations, `NativeDomainRegistry` is empty on
purpose, and [rules development process §3.7](rules-development-process.md)
forbids a new native card implementation. The
[architecture checker](../scripts/check-card-scale-architecture.py) ratchets
card-shaped modules and variants, full-clause constants, inline sentence
matches, program-shape dispatch and middle-tier sibling clusters against
`policy/card-scale-architecture.json`.

This plan therefore does not propose native registration for anything. The
concept-named typed actions that replaced the composites, such as
`EqualizeLandHandCreatureCounts`, `PartitionDefendersAndRestrictBlocks`,
`CreateRandomPileBlockDeclarationReplacement`, `ControlPlayerToPlayChosenHandCard`,
`ForceLandManaAbilitiesAndTransferPool` and `MayCastCreatureCardFaceDown`, are the
representation the cleanup chose. The only question this plan asks of them is
the one §3.7 already asks: has later IR made any of them a composite that
`AbilitySpec` can express in order.

Everything below is either outside the checker's inventory or is a duplicate
production path that [Architecture §1](spec.md) forbids regardless of card
identity.

## Findings

### F1. Cross-crate hash copies

[Code structure](code-structure.md) says `vizier-content-magic-compiler` reuses and
reexports runtime types instead of copying them, and `validate.rs` does so with
a one-line `pub(super) use`. Three files do not:

| Runtime owner | Compiler copy | Divergence |
|---|---|---|
| `vizier-content-magic/src/hash_program_ir.rs` (285 lines) | `vizier-content-magic-compiler/src/hash_program_ir.rs` (301) | 24 differing lines; 17 `hash_*_kind` functions identical |
| `vizier-content-magic/src/hash_program_static_helpers.rs` (70) | tail of the compiler file of the same name (lines 305-368) | byte-identical |
| `vizier-content-magic/src/hash_program.rs` (321) | `vizier-content-magic-compiler/src/hash_program_operation.rs` (264) | `hash_programs`, `hash_operations`, `hash_operation` identical except visibility |

`life_fraction.rs` and `compiler_draw_replacement.rs` are not text copies but
mirror encode and decode pairs over one register layout, and
`DRAW_REPLACEMENT_COUNT_CAPTURE` is declared in both crates. That is a second
owner for one fact under [Architecture §2](spec.md).

### F2. Spell and trigger resolution are planned twice

`game/resolve_core_action.rs` and `game/triggers_core_action.rs` match the same
19 `CoreActionEffect` variants and call the same functions per arm; only the
output sink differs (`SpellResolutionPlan` versus a local `Outputs` struct).
`resolve_flow::push_discard` and `trigger_effect::push_random_discard` have the
same body. `resolve_targets::plan_set_tapped_effect` and
`trigger_tapped::push_mutation` both wrap `trigger_tapped::mutation`.
`knowledge::spell` and `knowledge::mutation` differ only by sink. Of 66
`ProgramEffect` variants, 31 are handled only on the spell side; a trigger that
produces one returns `EngineFault::UnsupportedTriggerEffect`
(`game/triggers_core_action.rs:143`). A second `Outputs` sink exists in
`game/triggers_basic_effect.rs`.

### F3. Copied resumable-choice skeletons

The idempotent-replay tail (`if let Some(stored) = engine.idempotency.get_mut(&key)
{ stored.record_resume(meta, command); stored.outcome = outcome.clone(); }`) is
pasted 30 times in 22 files. `finish` is defined in 23 files, `plan` in 17,
`resume` in 15, `current_candidates` and `begin` in 14, `suspend` in 7.
`current_candidates` in `optional_attachment.rs`, `optional_destruction.rs` and
`optional_resolution.rs` are identical. `suspend` in `hand_size.rs:181` and
`resource_equalization.rs:414` differ only in the `InFlightSubject`. The
`let TargetRef::Object(..) = target else { return Err(UnsupportedTeamTarget) }`
guard appears 16 times in 12 files.

### F4. Typed actions whose runtime honours one operand value

IR v59 added the marked-land action so that it "carries the target, counter
kind and basic land type explicitly". `game/marked_land.rs:29` rejects any
counter other than `MIRE_COUNTER` and any mask other than `SWAMP_TYPE_MASK`.
`game/command.rs:96-127` hard-codes five per-basic-land
`SET_*_UNTIL_SOURCE_LEAVES_EFFECT` ids for one parameterised operation, and
`game/source_counter.rs:22-38` re-maps the same counter numbering by hand.

### F5. One reducer bypass

`game/face_down_cast.rs:356-370` clones the engine and writes
`card.face.clone_from(after)` through `objects_mut()` instead of applying the
`FaceStateChanged` event through the reducer. `game/combat.rs:409` consumes the
result. All other production mutation reaches
`apply_committed_batch_production` from `game/command.rs:928`; the setup and
subgame-start field writes precede the first event and are acceptable snapshot
boundaries.

### F6. Two recognizers for destruction

`compiler_destruction.rs:52-125` is a table of 17 exact sentences, each mapped
by hand to `destroy_target` or `destroy_all_type`. `compiler_activated_destroy.rs`
is a compositional parser for the same phrase family that handles colour,
subtype and "creature or land" shapes the table does not. `compiler_modal.rs:171`
strips the `• Destroy target` prefix a third time. The checker counts the table
because its arms are `=>` matches; the 38 `cursor.take("<sentence>")` sites in
the compiler are not counted by `inline_full_clause_match_count`.

### F7. Card-named compiler modules that are one-card templates

| Module | Evidence | General form |
|---|---|---|
| `compiler_gaea.rs` | formats the card name into a two-sentence clause and compares for equality (lines 13-16) | the activated half already delegates to `basic_land_type_resolution`; the static half is a Forest-count CDA |
| `compiler_activated_card_name.rs` | three consecutive whole-sentence `take` calls; `missed_damage: 2` is a constant | parse the damage amount |
| `compiler_source_counters_chromatic.rs` | exact sentences; splices three operations ahead of `compiler_value_choice::lower` | compose `ChangeSourceCounters` with `ScalarValueChoice` |
| `compiler_triggers_ice.rs` | one exact sentence; `minimum: 4, maximum: 4` | parse the cardinal; the trigger parser already supports `ResolutionPaymentSpec` |

The checker's card-name match did not flag these because the module names use
partial or possessive forms. `compiler_activated_tinder_tests.rs`,
`compiler_ice_proofs.rs` and the other `_ice_` files are proof bundles keyed by
Oracle id, not templates, and stay.

### F8. Small parser clones

Three W/U/B/R/G tables (`compiler_numeric.rs:67`, `compiler_mana.rs:50`,
`compiler_activation_mana.rs:18`); four `Add {...}` parsers in
`compiler_mana.rs`; three `parse_signed`; two to three `parse_mana_symbol`;
three number-word paths. `take_schedule_boundary_for` rejects Upkeep, so six
sites hand-roll "at the beginning of the next end step". The schedule program
builders at `compiler_schedule.rs:726` and `:751` differ by one boolean; the
object-set variant at `:777` already takes that boolean as a parameter.

### F9. No IR visitor

`EffectSpec` has 180 variants and four separate full structural walks:
`hash_program.rs` with its shards, `compiler_numeric_effect_unreachable.rs`
(180 arms, every body `unreachable!`), the lowering fan-out, and
`ability_references.rs`. `Operation` has six walkers across the two crates:
two hashers, the catalog codec, `static_program.rs` decode, and the
`rules_text` decode and render pairs.

### F10. One verified card carries about twelve artifacts

| Artifact | Kind |
|---|---|
| `compliance/cases/**/<card>.mtg` and `.check` | authored |
| `fixtures/card-support/<SET>/cards/xx/<oracle_id>.json` | status record |
| `compliance/coverage/sets/<SET>.conf` block and `comprehensive.conf` | generated from the JSON by `generate-compliance-indexes.py`, committed |
| `design/early-expansions/<SET>-tracker.md` row | generated by `card_set.py`, committed |
| `fixtures/card-evidence/<SET>/cards/xx/*.evidence` | proven subset of `fixtures/cardpacks/**/*.evidence`; no Rust reader |
| `fixtures/cards/sets/<SET>/playtest.jsonl` line | byte-identical subset of `supported-playtest.jsonl`; `unlimited-candidates.jsonl` equals `unlimited-playtest.jsonl` |
| `fixtures/cards/*audit.json` and `policy/card-scale-middle-tier-census.json` entries | third and fourth status ledgers |
| `policy/card-scale-behavior.json` fingerprint | state hash over cases `.check` already asserts |

Commit `e96310fa2` touched three derived files for one strengthened case;
`bbf67f9f0` re-baselined all 24 fingerprints for one engine change. The
fingerprint's stated target, `runtime_card_debt`, is empty. 27 oracle ids are
recorded in two set directories with conflicting status; Icy Manipulator is
`verified` under 2ED and `pending` under ICE.

### F11. Test harness sprawl

Five `struct Driver` definitions exist (`vizier-compliance/src/execute.rs`,
`vizier-magic/tests/full_game.rs`, `vizier-magic/tests/vizier_mtg_hymn_to_tourach_tests.rs`,
`vizier-magic/src/game/combat_tests.rs`, `vizier-magic/src/performance/o2.rs`), plus
harnesses in `vizier-magic-wire`, `vizier-server` and `vizier-game-core`. 51 files
define a private game builder; 28 define `fn engine()` from one 15-line
template; 73 test files inline Oracle JSON. Of 820 parseable inline Oracle
literals, 684 use oracle ids that exist in no fixture (fictional test cards,
as [rules development process §3](rules-development-process.md) asks for
identity-independence tests), 125 share an id with a fixture but carry
different fields, and only 11 are byte-identical to a fixture line. Inline
literals are therefore not duplication and stay. 45 test files mutate arenas
directly, which [Architecture §13](spec.md) discourages. The Hymn to Tourach
engine test asserts RNG draw positions, checkpoint replay and copy survival
after departure; those are engine facts the `.mtg` grammar cannot express, so
it stays in Rust on the shared driver. The September 14 Aura regressions are
bot-search and evaluation assertions (search chooses Pass, the untap predicate
observation), not rules cases, and are not listed in `required-tests.json`;
they also stay in Rust.

## Work items

Order by risk. Items E1 to E3 are representation-only and must preserve
canonical state hashes and event bytes. Items E4 to E7 change engine structure
and follow the small-step rule: one family per change, characterization first.

### E1. Delete the compiler hash copies

Status: done.

`vizier-content-magic` exports its program hashing as `program_hash`; the compiler's
`hash_program_ir.rs`, `hash_program_operation.rs`, `hash_program_arithmetic.rs`
and the copied tail of `hash_program_static_helpers.rs` are deleted and the
compiler imports the runtime owners. `DRAW_REPLACEMENT_COUNT_CAPTURE` is
imported from `vizier-content-magic`. The life-fraction encoder stays in the
compiler because it is lowering, not runtime; `compiler_subgame_tests.rs`
already round-trips it through the runtime decoder, which is the ownership
link. The architecture check's authoring-owner rule now rejects any program
hash function declared outside `vizier-content-magic`. Hash tests, fingerprints and
clippy are unchanged.

### E2. Collapse the evidence layer

Status: moved to the [pipeline plan](card-pipeline-consolidation.md) as D8.

Every artifact in F10 is written or read by the deployed card pipeline:
`card_set.py` writes the per-set status records, per-set JSONL and trackers as
cohort membership state (a reprint such as Icy Manipulator is a separate ICE
cohort record, not a contradiction of the 2ED record); `card_evidence.py` and
ten `card_agent_*` modules split and read the evidence shards; ten pipeline
modules compare the state hash in `card-scale-behavior.json`; and the
coverage `.conf` files are read by the compliance runner, the catalog proof and
the increment checks. Changing those formats from the engine side would break
the in-flight epochs the pipeline memory describes. The engine-side acceptance
stays as stated below; the contract changes are pipeline work.

### E3. One Rust test harness

Status: done.

`game/test_support.rs` owns `Driver`, `object_in`, the battlefield builders
and the engine constructors that `combat_tests.rs` used to own for its 25
child modules. The driver gained checkpoint mirroring, `pass_holder` and
`resolve` from the Hymn harness. `tests/full_game.rs` and the Hymn engine
test moved into the crate as `game/full_game_tests.rs` and
`game/hymn_to_tourach_tests.rs` on that driver; their names in
`policy/required-tests.json` follow. `game/tests.rs` re-exports the shared
`object_in` for its children. The three `move_card` helpers were found to have
different semantics (index-based zone batch, cross-game fixture transfer and
state-level proposal) and stay. The performance harness driver in
`performance/o2.rs` is a feature-gated, non-panicking workload driver and
stays. Inline Oracle literals, the Hymn conversion and the Aura cases were
withdrawn for the reasons in F11.

### E4. Unify spell and trigger planning

Status: done for core actions; follow-up for the remaining program effects.

`game/core_action_plan.rs` owns the planner for every `CoreActionEffect`,
taking a typed `CoreActionSource` (spell or ability; the resolving stack
object and the ability's source are carried separately because regeneration
shields cite the former) and a `CoreActionSink` that either resolution builds.
`resolve_core_action.rs`, `triggers_core_action.rs`, the two discard pushers,
`resolve_targets::plan_set_tapped_effect` and `knowledge::spell` are gone;
`trigger_tapped::push_mutation` takes an optional payment plan for both.

Follow-up: `resolve.rs` and `triggers_plan.rs` still dispatch the other
`ProgramEffect` variants through separate matches with 31 spell-only arms. The
shared sink is the seam; the next step is to move `SpellResolutionPlan` onto
it and route the trigger planner's remaining arms through the same modules.

### E5. One resumable-choice driver

Status: done for the copied skeletons; the generic driver remains.

The engine now owns `stored_resume` (the pending-command lookup and exact
resume short-circuit, 21 sites), `record_resumed_outcome` (the resume tail, 27
sites), `object_target` (11 sites), `stack_ability` (the `optional_*`
candidate lookups) and `in_flight::suspend_object_group_choice` (three
identical suspend bodies). `InFlightStage` and its encodings are unchanged.

Follow-up: the per-stage `begin`, `plan`, `finish` and `resume` functions
still share only vocabulary. A driver parameterised by subject, choice
specification and completion callback would replace them; it is a larger
design step than this plan takes.

### E6. Honour typed action operands

Status: reducer purity and the counter table done; the land-type operands need
a representation change.

`face_down_cast::combat_calculation` applies each reveal through the
production reducer on its clone and reports an application fault instead of
patching card faces. `source_counter::kind_id_from_runtime_tag` maps through
`CounterKind::from_runtime_tag`, so the content crate's table is the one owner.

The marked-land guard and the five per-land effect ids are the same fact: the
`SetBasicLandType` characteristic operation binds its subtype and required
counter at effect-kind registration, so a typed action can only select an
already registered kind. Honouring the operands needs a captured-subtype and
captured-counter variant of that operation with its own capture layout, which
is a new effect kind and export layout, not a call-site change. That is a
separate compatibility increment. The concept-named typed actions were
reviewed against §3.7: each still composes a procedure the IR cannot yet
express in order (ordered APNAP equalization, combat-declaration replacement,
temporary decision authority, alternative casting with reveal replacements),
so they stay as the cleanup left them.

### E7. Compiler recognizers

Status: done except the fold trait.

- `compiler_destruction.rs` owns `parse_destroy_target` and
  `parse_destroy_all`; the activated path calls them and its own module is
  deleted. The spell path keeps every tag the sentence table used and leaves
  creature targets to their existing owners.
- The four one-card modules are dissolved: the enter-sacrifice trigger and the
  card-name reveal parse their cardinal, the counter colour choice accepts
  any counter kind, and the Forest-count and land-type-until-leaves clauses
  live in `characteristic_count.rs` and `compiler_land_type.rs`. Tag strings
  are retained so fingerprints do not move, even where a tag still names the
  first card's number or counter.
- One `parse_signed`, one `plural_basic_land_type` (which also had a third
  copy in the trigger parser), one colour-symbol table and one cardinal-word
  parser; the scheduled destroy builder takes its regeneration flag.
- `inline_full_clause_match_count` now counts sentence literals consumed by a
  clause cursor; the baseline records 122 such sites where the ratchet saw 38.
- Not done: extending `take_schedule_boundary_for` to Upkeep (the six
  end-step sites consume the phrase as a delimiter inside larger templates, so
  the helper does not fit them without reworking those templates) and the
  fold trait over `EffectSpec` and `Operation`. The latter is the remaining
  structural item and should follow once the middle-tier variant census
  stops moving.

## Non-goals

- No native registration, native descriptor or exception record is created by
  this plan except through the E6 review.
- No IR, catalog, ruleset or manifest version change. Items that would need one
  are out of scope and belong in a separate compatibility increment.
- No change to the compliance grammar or to what a `Verified` card requires.
