# Compliance authoring cleanup

Status: implemented

Progress: A through E are complete. All
shipped suites own final checkpoint and replay checks; all 242 set cases are
free of authored runner directives; and 728 redundant trailing directives have
been removed from foundation cases. Language 2/profile 2 removed the unused
transport directives and reserved their Protobuf tags. Language 3/profile 3
then replaced the parallel combat shortcuts and explicit declarations with
one `attack`/`block` grammar: `hold` preserves an open declaration boundary
when a later action must occur. Twenty foundation cases retain 25 intermediate
checkpoints, with one unique `persistence:<family>` owner for each serialized
boundary. Concise local operations remain available to keep cases focused, but
the remaining delayed-keyword form now lowers directly to generic activation,
target, keyword, duration, and scheduling fragments instead of a card-shaped
compiler variant.

Against the pre-cleanup 760-case baseline, median/p90 semantic lines fell from
30/43 to 28/41, median/p90 authored actions fell from 4/10 to 2/8, and total
authored actions fell from 3,621 to 2,433 without reducing the direct-fact or
production-path coverage.

## Objective

Make compliance cases describe game setup, game actions, and the smallest final
facts that prove the behavior. Routine persistence verification belongs to an
execution policy. Explicit persistence directives remain only where crossing a
particular suspension or restore boundary is the subject of the case.

This is the independent C6 lane from the
[card-scale cleanup plan](card-scale-cleanup.md#c6-simplify-compliance-authoring-and-ownership).
It does not change engine semantics or compete with native-retirement work.

## Coordination

Work lands in narrow commits. After each verified commit, fetch and rebase onto
the current `main` before starting the next slice. Fixture-wide rewrites begin
only from a clean rebased tree. If a backend migration edits the same parser or
fixture, preserve the backend result and replay the mechanical compliance
rewrite on top.

Do not edit generated cardpack, evidence, audit, or browser-support artifacts in
this lane. Compliance indexes are refreshed only when fixture headers or suite
membership require it.

## A. Move routine persistence to suite policy

Suite manifests declare whether execution should append a final checkpoint
round trip and production replay assertion. The runner materializes those
checks into a canonical execution-only copy of the source case. Adapters still
receive ordinary source text and need no protocol or transport change.

The transformation removes equivalent trailing persistence directives before
appending the configured canonical pair. It preserves intermediate directives,
labels, game actions, and the checked-in authoring source.

Acceptance:

- every shipped suite declares its checkpoint and replay policy;
- single and batch transports execute the same transformed source;
- runner tests cover policy validation, canonicalization, and byte limits; and
- the portable adapter contract remains protocol version 2.

## B. Remove routine directives from set cases

Remove every explicit `checkpoint` and `assert_replay` statement from set-owned
cases. Final persistence remains covered by the set suite policy. A checkpoint
that currently crosses a suspended decision moves to the smallest foundation
case that owns that continuation contract; it is not retained in the canonical
card composition proof.

Acceptance:

- no case under `compliance/cases/sets` contains a runner directive;
- all set checks remain byte-for-byte unchanged unless a behavior defect is
  discovered separately;
- all 292 canonical identities retain their verified coverage; and
- the set suite passes through both the persistent batch adapter and at least
  one single-process portability sample.

## C. Narrow explicit persistence coverage

Classify foundation directives by the boundary they exercise: ordinary state,
pending payment, pending target or choice, hidden-zone ordering, random result,
delayed work, checkpoint restore, or replay. Retain one focused interaction
matrix per persisted continuation family. Remove trailing routine directives
from every other foundation case because suite policy owns them.

Give retained cases a unique `persistence:<family>` tag that states the
boundary. Keep authored replay and reconnect integration outside the semantic
card corpus when they require a transport session rather than an engine
checkpoint.

The semantic corpus owns this end-to-end matrix:

| Persistence family | Owning case | Restored boundary |
| --- | --- | --- |
| `basic-land-type` | `chosen_basic_land_type_aura_all_options` | mandatory land-type choice |
| `chosen-source-effect` | `chosen_source_prevention_locks_source` | selected source held in an active effect |
| `combat-state` | `forced_blocker_blocks_all_attackers` | combat requirements before blocker declaration |
| `delayed-work` | `activated_threshold_pump_sacrifices` | scheduled next-end-step sacrifice |
| `discard-placement` | `effect_discard_may_topdeck` | ordered hidden-zone placement decision |
| `entry-copy` | `enter_as_copy_adds_card_type` | replacement-time copy choice |
| `face-down` | `face_down_cast_reveals_before_tap` | multi-stage face-down cast resolution |
| `hidden-exposure` | `activated_look_at_hand` | viewer knowledge before later hand mutation |
| `hidden-order` | `library_top_reorder_preserves_chosen_order` | each partial library-order selection |
| `mana-ability` | `drain_power_chooses_each_land` | mana ability requested during resolution |
| `object-choice-cancel` | `false_orders_declines_reassignment` | optional object choice cancellation |
| `resolution-object-choice` | `activated_chosen_discard` | ordinary object choice during resolution |
| `resolution-payment` | `counter_unless_paid_accepts_payment` | optional payment during resolution |
| `special-action-payment` | `channel_payment_source_is_transactional` | payment sourced by a special action |
| `stack-history` | `death_history_counters_and_pays_before_resolution` | unresolved stack and death-history state |
| `tap-state` | `targeted_tap_choice_taps` | binary tap-state choice |
| `target-choice` | `spell_copy_replaces_target` | successive target choices during spell copy |
| `temporary-effect` | `temporary_self_animation_expires` | active duration before expiration |
| `turn-untap` | `untap_maximum_distinct_types` | partial turn-untap selection |
| `variables` | `bounded_x_counter_activation_payment` | bounded variable choice |

The lower-level checkpoint matrix in
`crates/vizier-magic-wire/src/wire/checkpoint_tests.rs` owns exhaustive wire
coverage for all 13 `OpenDecision` variants, including variants without a
dedicated compliance action. The table above proves representative text-adapter
execution and the non-decision state that would disappear before a final suite
checkpoint.

Acceptance:

- explicit directives occur only in uniquely tagged persistence-owned
  foundation cases;
- every persisted continuation kind has focused checkpoint evidence and the
  suite policy supplies replay evidence;
- no set case duplicates a persistence matrix; and
- removing a retained case would leave a named persisted boundary uncovered.

## D. Cut over the source grammar

After the corpus no longer depends on them, remove the unused `disconnect` and
`resend` directives and reserve their Protobuf field tags. Because accepted
source meaning changes, publish compliance language version 2 and a matching
default-profile version instead of silently changing version 1. Keep version-1
decode support only if an external consumer requires a transition window.

The version-2 profile defines final checkpoint and replay behavior through
suite policy. Fixture authors do not spell those routine checks.

Acceptance:

- the grammar, parser, conformance vectors, example adapter, scaffolder, and
  capability metadata agree on the new version;
- the removed directives fail with located source diagnostics;
- Protobuf tags 2 and 3 in `RunnerDirective` remain reserved; and
- compatibility policy records the source-language change without changing
  state, event, cardpack, or public game protocol versions.

## E. Simplify actions and local definitions

Consolidate duplicate action spellings and replace card-composite local ability
phrases with the same orthogonal `AbilitySpec` fragments used by Oracle input.
Migrate only rule families whose typed backend representation has landed. This
slice rebases after each backend family and never invents a temporary test-only
operation.

The combat spelling consolidation is complete in language 3. Both a concise
unblocked combat and a combat that remains open for blockers start with
`attack`; the latter adds `hold`. `block` owns the blocker-assignment form.
The parser emits only `DeclareAttackersAction` and `DeclareBlockersAction` for
these source forms, while the older typed message fields remain decodable for
internal compatibility. All 760 cases migrated together, and their production
command traces and event chains remained unchanged.

After each family, remove duplicate semantic edge cases from set fixtures when
the owning foundation cases already prove them. Preserve concise fixture mana
when production and provenance are not the subject.

Acceptance is inherited from C6 in the card-scale cleanup plan. In particular,
the corpus must retain production commands, decisions, direct typed-fact
observations, and the measured behavior of all 760 starting cases.
