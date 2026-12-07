# Effect state for independent bot roots

Status: active

This audit supplies the effect projection/construction step of
[generic production state](bot-generic-state.md). It does not grant full root
admission. Paths below are relative to `crates/vizier-magic/src/`.

## Existing owners

`state/entity_effect.rs` owns all six effect families. The shared mapping in
`state/entity_effect_mapping.rs` preserves their fields, and `SemanticSetup`
installs freshly bound records through the production reducer and validators.
Neither reconstructing current characteristics nor replaying the originating
spell is a replacement for these retained records.

`game/command.rs::boundary_event` defaults `EffectCreated` to Public, as it does
many other full mutation payloads. This broad event flag does not establish
permission for every nested reference or captured value. The bot must not read
the journal or copy raw engine effects based on that flag. `EffectState` does
not retain a separate per-recipient disclosure record.

## Continuous effects: examined construction paths

A source census of non-test `game/` files with literal continuous-effect
construction found the five owners below. Their constructors and the production
characteristic operation readers were examined. This does not certify every
producer of the other five effect families, state extensions, or future
constructors that enter through a different path.

| Owner | Retained meaning | Required projection treatment |
|---|---|---|
| `game/effect_power_toughness.rs` | Target and signed captured P/T values; modify, set both, or set power alone. | Keep the chosen values and optional operand layout. Do not evaluate the current target to recreate historical adjustments. |
| `game/effect_creation.rs` | Declared/captured characteristic changes: P/T, type mask/change mode/subtype, controller, color, basic-land type, keywords; grouped contribution ranges and per-part recipients. | Interpret through the production registered operation and its operand slots. Preserve group ranges, optional slots and shared operands. Pinned metadata validates registry-backed integer meaning; a scalar's Rust type is not its whole meaning. |
| `game/text_word_choice.rs` | Chosen source/target word substitutions using BasicLandType or Color values. | Retain ordered from/to values, including repeats across occurrences. Do not derive the original words from already substituted text. |
| `game/marked_land.rs` | Target-bound basic-land-type effect associated with the counter operation; accompanying scheduled marker is a separate effect. | Keep required-counter and intrinsic-mana metadata from the registered operation. A continuous row cannot substitute for its scheduled companion. |
| `game/lingering_static.rs` | Static contributions retained after source departure: add creature type, use mana value for P/T, remove abilities; explicit recipients and historical source. | Zero operand captures are meaningful. Preserve the historical source, recipient set and remaining duration instead of recreating an active static source. |

The characteristic readers are owned by `state/characteristics.rs`,
`state/characteristics/captures.rs`, and the lingering-operation owner in
`state/characteristics/static_contribution.rs`. They use the registered
`CharacteristicEffectOperation`, not an originating card name or spell opcode
sequence. Source-state and duration-condition readers remain relevant even for
zero-capture operations.

## Shared operand metadata

`CharacteristicEffectOperation::visit_captures` exposes all thirteen current
reader variants exhaustively. It reports Object, Integer, Player, Color,
Keyword, or BasicLandType slots in reader order. Optional slots are absent when
unused; repeated positions stay repeated. `CharacteristicRules::effect_operation`
is the common registry lookup used by ordinary effect application and this
introspection seam.

`validate_capture_shape` checks a complete part operand slice. It rejects missing
slots, wrong types, holes, conflicting aliases and unexplained extra values.
Same-type repeated slots remain valid. It works with rebound object identities
and does not require or expose a native object arena. Out-of-range indexes fail
before allocation proportional to the index. It does not change ordinary
characteristic evaluation or existing codec behavior.

This is necessary for disclosure: merely accepting every `TypedValue::Integer`
in an effect vector would also accept an unused private value. It is not
sufficient for disclosure. The exporter must still establish source/recipient
permission, validate content and scalar meaning, and preserve all relationships.
A typed Object slot does not authorize the referenced object's hidden identity.
An exported part must be validated using its capture range, not against another
part's operands or the entire concatenated capture vector.

## Other families: findings and remaining audit

| Family | Examined evidence | Unfinished permission/construction work |
|---|---|---|
| Replacement | `effect_creation::replacement_effect_event` distinguishes outside-game draw, library-selection draw count, and targeted replacements. | Program/definition consistency, remaining uses and rule-specific captures; do not treat a library-selection replacement as knowledge of selected library cards. Complete the other constructor and reader paths. |
| Prevention | `prevention_creation.rs` and `prevention_matching.rs` use selected source/recipient captures, predicate-specific layouts and remaining shield amounts. | Map departed selected sources, preserve consumed capacity and tie order, share the existing matching layout rather than a bot-specific predicate implementation. |
| Query | `rule_query_effect.rs` builds typed subject permissions; `controlled_play.rs` also uses a rule-source permission to retain controlling-player authority for a selected resolving spell. | Authority and controlled-player knowledge cannot be dropped or inferred from public source visibility. Enumerate all query tags and readers. |
| DelayedTrigger | `schedule.rs` accepts typed captures from scheduled program requests and can append linked-event subjects. | Retain the declared ability, source snapshot policy, cancellation cost, capture schema and trigger-time inputs. Classify each input's disclosure instead of exporting arbitrary scheduled registers. |
| Scheduled | `linked_exile.rs` retains primary historical information and an ordered tracked set; `phasing.rs` retains a group and phase-in flag; `damage_history.rs` retains a damaged object marker. | Preserve first-element roles, attachment/group membership, source release and arming semantics. These are distinct state capabilities even when they share the Scheduled enum variant. Finish the remaining schedule producers/readers. |

The constructor census also identifies `combat_partition`, `random_block_assignment`,
`life_paid_mana`, `unblockable`, `untap_step_restriction`, `destruction_replacement`,
`forced_blocking`, `skip_replacement`, `regeneration_prohibition` and
`damage_death_replacement`. Their presence is an audit work list, not completed
permission coverage. Mutation/removal readers and extension entry paths must be
included; a constructor-text search is not proof of completeness.

## Next integration

Steps 1–3 are implemented for continuous effects in native reference schema 17
([graph export](bot-state-coverage.md#continuous-effects-in-the-reference-graph)),
for replacement and prevention effects in schema 18 through a
production-owned layout table
([interception effects](bot-state-coverage.md#interception-effects-in-the-reference-graph)),
and for query, delayed-trigger and scheduled effects in schema 19
([remaining families](bot-state-coverage.md#query-delayed-trigger-and-scheduled-effects)).
Step 4 has a reconstruction owner
([effect reconstruction](bot-state-coverage.md#effect-reconstruction)); retained
card and ability sources for it remain.

1. Add bounded continuous-effect projection using the production registry and
   shared operand metadata. Validate every part's consumed slots and account for
   unused portions of the enclosing vector. No card-name or spell-program-shape
   gate. Unknown operation metadata and unexplained captures reject.
2. Establish permitted source, affected-set, captured-reference, duration and
   dependency bindings. Historical sources join the existing exact-incarnation
   closure. Do not infer full source permission from definition visibility alone.
   Explicitly reject unsupported disclosure rather than omit a required effect.
3. Share effect occurrence and history namespaces with the object graph. Preserve
   occurrence multiplicity, timestamp ties, dependency edges and application
   order under independent identity allocation. Audit tie breaking before using
   native arena iteration as semantic ordering.
4. Reconstruct those rows with the shared effect mapper in the atomic setup
   transaction alongside their objects and supporting effects. Compare derived
   characteristics, legal actions and future expiry/departure transitions. A
   standalone component remains labeled incomplete until the whole root exists.
5. Complete permission and construction coverage for the other families, then
   include them in full-root validation, hidden-state sampling, portable parity,
   unchanged recipe duels and deadline/strength evidence.

Required regressions include grouped type/P/T changes, multiple ordered pumps,
control/text/keyword changes, source departure, equal-time dependencies, shared
operand slots, a damaged creature surviving atomic setup, and conditional expiry.
Hidden allocation/order twins must agree. Private source/target, foreign scope,
missing dependencies, unused/unknown captures and invalid ranges must reject
without modifying the source engine. Native component tests do not establish the
1 MiB portable envelope, 128 MiB WASM limit, 1500 ms deadline or bot strength.
