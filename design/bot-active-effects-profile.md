# Active effects and paid abilities in independent search

Status: historical

See the [checkpoint handoff](bot-checkpoint.md) for current verification, known
failures and the ordered restart plan. The broader implementation remains unfinished.

The [generic production-state direction](bot-generic-state.md) supersedes this
profile-by-profile implementation order. Preserve the effect/visibility tests
and production-owner inventory below as requirements for shared reconstruction;
do not implement another card-specific transition model.

9 September 2026

## Goal and baseline

Extend independent simulation to retain active continuous effects and execute
ordinary paid activated abilities through Vizier's production engine. Prioritize
mechanics in the actual Adventure opponents: Giant Growth, Dragon Engine and
Frozen Shade, followed by simple auras and aura activations. Continue toward
complete monster decks and the broader Revised pool. The first admitted slice
is a dependency step, not a reduced replacement for that goal.

The [simulation plan](bot-simulation-engine-plan.md) owns the overall effort.
[V8 targeted spells](bot-targeted-spells-profile.md) has passed its native/WASM
fixture parity matrix; current policy/performance and complete-duel gates remain
in progress. Browser integration, owned by the hosted service, has a separate
host/journal seam. This document proposes the next card-coverage extension and
does not claim implementation, a built artifact, or a browser release.

V8 uses simulation ABI 6 and observation schema 8 with Game ABI 10. Preserve its
frozen protobufs and profile behavior. Proposed next names are
`DeclaredActiveEffectsV1`, observation schema 9 and simulation ABI 7; confirm the
numbers against the next committed boundary before implementation. Game ABI 10
can retain optional simulation exports. Aura support needs a separately admitted
profile and its own acceptance gate; do not widen a released profile silently.

Current Adventure recipes live in that repository's
`src/content/revised-opponents.ts`. The checked Revised source is
`fixtures/products/sources/3ED.json`. Card names below identify test coverage;
runtime admission must inspect pinned typed definitions and IR.

| Recipe/mechanic | First useful coverage | Remaining full-deck dependencies |
|---|---|---|
| Woodland scout: four Giant Growth | Targeted +3/+3 until end of turn; active effect after the spell leaves the stack | Ley Druid/Elves mana behavior, sphere triggers, Wanderlust, Instill Energy, creature keywords/triggers |
| River scout and keep wolf: three Dragon Engine each | Repeated `{2}` activation for +1/+0 until end of turn | Other artifact, bounce, upkeep and static-restriction mechanics |
| Moss wolf: three Frozen Shade | Repeated `{B}` activation for +1/+1 until end of turn | Regeneration, sweeper/draw artifacts, triggers, rituals and variable spells |
| Ford sentinel / moss wolf: Holy Strength / Unholy Strength | Attached static +1/+2 / +2/+1 | Other removal, prevention, banding, protection and restrictions |
| Holy Armor, Blessing, Firebreathing | Attached static modifier where present, plus paid temporary pump of the attached creature | Aura lifecycle and exact activation source/recipient semantics |
| Wanderlust, Unstable Mutation, Instill Energy | Later aura-dependent increments | Upkeep triggers/damage/counters; attack-only permission; once-per-turn activation tracking and untap |

## Production owners to reuse

Paths in this table are under `crates/vizier-magic/src/`.

| Owner | Existing responsibility |
|---|---|
| `game/evaluator_action.rs`, `game/evaluator_effect.rs` | Verified programs emit `ProgramEffect::CreateContinuousEffect` with tagged `ProgramCapture` values: integer, object reference or target |
| `game/effect_creation.rs` | `push_continuous_effect` resolves compiled contributions, captures, affected sets and duration; groups multiple layer parts into one effect; `append_continuous_parts` maintains capture ranges |
| `game/effect_power_toughness.rs` | Shared constructors create pump/base-stat `EffectCreated` events with typed captures and the production layer operation |
| `state/entity_effect.rs`, `state/value.rs` | One `EffectState` owns source/controller, duration, provenance, captured values and grouped `ContinuousEffect` parts; `AffectedSetPolicy` distinguishes dynamic, locked and spell-successor targets |
| `state/characteristics/layer_order.rs` | Orders applicable parts by layer, timestamp, effect/part identity, then explicit/read-write dependencies; falls back to timestamp ordering for dependency cycles |
| `state/characteristics/effect_application.rs`, `power_toughness.rs`, `static_contribution.rs` | Apply the shared characteristic operations and printed static contributions |
| `state/characteristic_effect_index.rs`, `state/validate_effects.rs` | Maintain candidate indexes and validate capture ranges, references, duration and content consistency |
| `game/effect_creation.rs::effect_duration`, `state/characteristics.rs::duration_active` | Construct/evaluate turn, combat, next-turn/step and source-dependent durations |
| `game/turn.rs`, `game/turn_preparation.rs` | Expire effects through production boundary mutations, including cleanup; use the normal state-based/priority consequences |
| `state/transition_apply.rs` | Expire effects when locked recipients/source-dependent intervals leave; remap surviving source/capture references to LKI; preserve the special spell-to-permanent successor rule |
| `game/activation.rs`, `activation_timing.rs`, `payment.rs`, `mana.rs` | Validate activation authority/readiness/timing, open target/payment choices, pay costs and construct stack abilities |
| `game/resolve.rs`, `game/triggers.rs` | Resolve spell/ability programs through the evaluator and ordinary rules boundaries |
| `game/aura_resolution.rs`, `permanent_resolution.rs` | Validate aura targets and create attachment relations during the common permanent-entry transaction |
| `game/state_based.rs`, `query_attachment_target.rs` | Check ongoing aura attachment legality and remove illegal/unattached auras through normal rules |

The compiler owners include `compiler_continuous_effect.rs` and
`compiler_activated.rs` in `vizier-content-magic-compiler`. The latter already lowers
self and attached-creature pumps into ordinary activation metadata and
continuous-effect creation. Inspect their compiled outputs when defining the
admission descriptor; do not invoke the source parser during a game.

## V8 gaps that this extension must close

`SimulationObservation` currently has no active-effect or attachment relation
inventory. `projection_simulation.rs` canonicalizes permanent facts and public
stack/target roles, while `projection_analysis.rs` reports current derived
power/toughness. Derived stats alone cannot reconstruct an effect's expiry,
source relationships or interactions with later modifiers. Do not turn those
numbers into new base stats or counters to make import succeed.

`analysis/materialize.rs` already constructs a new production engine, places
hypothesis cards, replays stack/payment/combat and verifies its re-exported
observation. Add effect installation within this construction transaction and
retain that round-trip check. No live `EffectState`, checkpoint, continuation or
effect arena can serve as input.

Three narrower assumptions also need changes:

- `analysis/simulation_payment_root.rs` accepts only `Spell` announcements in
  the viewer's hand. `SimulationAnnouncement` already names activated abilities,
  but validation/preparation/replay must support a battlefield activation.
- `analysis/simulation_ability_stack_root.rs` requires a tapped source, one
  target and a unique source across stacked abilities. Dragon Engine/Frozen
  Shade have no tap cost, no targets and may have several activations on stack.
- `analysis/simulation_spell_mana.rs` allocates historical funding for casts.
  It must handle admitted paid ability announcements too, reserving mana for
  the entire mixed stack, current floating pool and pending payment.

`projection_simulation_ability.rs` also assumes one fixed-damage ability per
definition when identifying a stacked ability. Replace that assumption with
the admitted printed ability descriptor and ordinal. Keep intrinsic ordinals
distinct from the effective ordinals for granted abilities in `activation.rs`.
Granted/copied abilities require provenance beyond the initial intrinsic slice.

## First profile: effects and paid pumps together

Implement active constant P/T effects and ordinary mana-paid self pumps in one
coherent profile. A paid activation that works only until its first resolution
would fail on the next fresh observation, so effect export/import is a release
dependency of Dragon Engine/Frozen Shade.

Admit the existing supported mechanics plus exact typed forms for:

- One ordinary targeted creature P/T modifier spell, fixed signed amounts,
  until end of turn; Giant Growth is the real positive case.
- Intrinsic battlefield non-mana activated abilities, controller authority,
  fixed generic/colored mana costs, no source tap/disposition/counter cost,
  no additional costs, variables, modes, resolution payment or activation
  tracking; resolution applies one fixed self P/T modifier until end of turn.
- Their pending payments, multiple stack entries from one source and distinct
  resolved effect occurrences. Keep zero-target self resolution separate from
  an explicit target chosen by a player.

Derive cost requirements and recipient bindings from the compiled descriptor
and production subject queries. Validate the complete reachable ability and
creation-program shape, including captures, capability declarations and all
linked contributions. Reject a descriptor that has an unrepresented rider.
Use renamed equivalent fixtures and one-field near misses to establish typed
admission. Do not dispatch on the three card names or mechanic display text.

Admission is a function of both authorized unordered starting inventories,
pinned rules/profile and permitted context. An implementation may not decide
profile support by scanning which unsupported effect happens to exist in private
state. The public inventory closure must cover effects that admitted cards can
create throughout the rollout. Report incomplete knowledge explicitly when
permitted facts cannot reconstruct an admitted relationship.

## Typed semantic observation

Add a dedicated native owner, proposed `analysis/simulation_effect.rs`, with
bounded typed rows. These are semantic facts to resolve against the pinned
catalog, not a transport form of the private effect arena.

```text
SimulationEffect {
  handle: snapshot-local SimulationEffectHandle,
  template: {definition, ability_ordinal, creation_ordinal},
  source: SimulationSourceRef,
  controller: PlayerId,
  captures: ordered typed semantic captures,
  affected: LockedPresent(handles),
  lifetime: UntilCurrentTurnEnds,
  order_group: dense public relative-order rank
}

CaptureValue = Integer(i64) | Player(PlayerId)
             | PresentCard(AnalysisHandle) | DepartedCard(SimulationPastHandle)
```

`creation_ordinal` identifies a verified creation site within the pinned public
ability definition. Build this descriptor from typed compiled IR at admission;
use it to recover the production ability/program internally. Do not expose
ProgramId, EffectKindId, arena slot/generation, private capture-range offsets or
raw serialized evaluator registers. If several equivalent creation sites map
to the same semantics, give them a canonical public descriptor rather than
recovering private execution order. Keep the initial profile to an unambiguous
bounded site; general loops/modes need explicit public occurrence facts.

The descriptor owns the expected capture tags/types and constant values. Check
exact capture membership; no extra tags, missing recipients or unchecked
integer overrides. The first spells/pumps need fixed numeric values and a
source/target recipient only. Future dynamic values need a proof that the viewer
knows the captured value and that freezing it matches the production operation.
Do not substitute a current characteristic for a value captured at resolution.

Keep one row per effect occurrence and preserve grouped parts. Two +1/+1
activations are two effects even if their current total is +2/+2. Construct the
production parts and capture ranges from the descriptor; never accept a wire
instruction to install arbitrary layers or operations.

Source closure must include a resolved spell in the graveyard and a departed
ability source when production semantics retain it. Reuse snapshot-local
`SimulationSourceRef`/`SimulationPastHandle` and the V8 past-spell/permanent
owners. Extend their reachable closure to effect sources/captures and their
current visible endpoints before assigning canonical handles. Do not derive
handles from EffectId, ObjectId, component lineage, LKI index or allocation order.

A past fact adds no physical card. Reuse the hypothesis-owned witness that maps
permitted past facts to already counted known cards without replacement. An
identical second card must not inherit an earlier incarnation's effect. The
first profile can use the existing public graveyard closure; future moves to
exile or hidden zones need explicit knowledge/continuity support. Never inspect
a hidden zone to discover which current card corresponds to a public source.
Giant Growth after resolution is a required case, not an optional extension.

Locked active recipients must be current permitted objects in the first slice.
When one leaves, production removes the effect; a new incarnation receives no
old buff. Already selected stack targets may remain departed references so
production can invalidate them. `LockedSpellToPermanent` is a separate affected
set policy for later mechanics and must not become generic lineage following.

## Relative lifetime and ordering

For the first profile, `UntilCurrentTurnEnds` binds to the reconstructed current
turn and expires through normal cleanup. Export the public distinction between
an active duration and an expired one, including extra cleanup priority, rather
than raw TurnId, FlowId, GameInstanceId, timestamp or event-sequence values.
Do not reset duration merely because a root was re-imported.

Subsequent typed lifetime forms should encode semantic deadlines:
`UntilCurrentCombatEnds`, `UntilNextTurnOf(player)`,
`UntilNextStepOf(player, step, relative_occurrence)`, and
`WhileSourcePresent(source)`. Source-tapped intervals additionally need a
viewer-safe continuity fact: currently tapped alone cannot distinguish an
untap/retap that ended the old interval. `UntilEvent`, remaining uses and
conditional lifetimes require their own public facts and are not aliases for
permanent duration. Match production's controller binding and boundary order.

`layer_order.rs` uses timestamps and dependency relationships. Export only the
relative order/equality among relevant public effects, not numeric gaps from
the global clock. Assign fresh local timestamps to preserve those groups and
place new hypothetical effects afterward. Layer and capture grouping come from
the descriptor. For the first additive-pump slice, canonicalize ties by the
permitted relationship graph; never use the live EffectId tie breaker.

The general extension must preserve public effect dependency edges using
snapshot-local effect handles and reconstruct typed read/write relationships
from descriptors. Include their closure, even when an effect does not modify
the queried creature by itself. Do not export arbitrary private dependency IDs
or claim that equal current stats prove effects commute. Admission must reject
unrepresented ordering dependencies. Preserve timestamp fallback for cycles
through the existing production ordering owner when that profile is admitted.

## Constructing the independent production state

1. Validate the public descriptor/capture/reference graph and inventory before
   allocation. Canonicalize roles jointly with current/past cards, stack targets
   and payment sources. Include effects, lifetime/order and occurrence counts
   in observation equality, information hashes and search/planning identities.
2. Place hypothesis cards and establish public timing/readiness. Resolve past
   source witnesses through existing construction/zone-change owners. Allocate
   new hypothesis-owned effect IDs and local chronology.
3. Instantiate admitted effects through shared production construction helpers
   and commit ordinary `EffectCreated` events. Factor the existing effect builder
   if it needs explicit hypothesis-local duration/order inputs; both real
   resolution and semantic setup must use that one builder. Do not replay an
   imagined historical cast and refund its mana, or copy private effect state.
4. Install the complete simultaneous public state before running boundaries that
   could kill a pumped damaged creature or an aura-dependent zero-toughness
   creature. Preserve the existing bounded setup transaction and state-based
   rules, rather than suppressing rules during actual hypothetical play.
5. Reconstruct the mixed stack in order with production announcement, targeting
   and payment. Extend the joint funding witness to activated subjects using
   `requirements_for_subject` and the correct mana-spending category. Do not
   spend the same basic-land activation for two historical payments or consume
   mana reserved for the observed pool/pending prefix.
6. Recreate recipient-owned pending activation payments through
   `ActivateAbility`, explicit source selections and existing payment choices.
   Keep selected mana order, original transaction binding and cancellation.
   Repeated ability activations are distinct; repeated use of a mana source is
   a different mechanic and requires an independently valid funding history.
7. Re-export and compare complete permitted facts, effective characteristics,
   effect/attachment relationships and legal actions. Fail construction if they
   differ. Continue actual rollouts through normal validators, evaluator,
   reducer, duration expiry, state-based actions and projection.

Keep source-tap cost separate from mana costs. A tapped Dragon Engine can still
use its admitted non-tap ability when production permits it. Summoning sickness
does not prohibit that ability. Payment cancellation restores only production
planning changes and cannot undo an already resolved pump. Extend the policy's
cycle/progress accounting so a paid pump is not treated as a reversible planning
loop, and a chain of repeat activations remains bounded by real resources/work.

## Aura and other dependency increments

Simple static auras can follow the effect/activation slice. Add a typed
`SimulationAttachment {source, recipient}` edge between current public cards.
Use `aura_resolution`, `permanent_resolution` and the production relation event
constructor for setup/entry; preserve target validation and state-based removal.
Static aura bonuses come from their pinned definition plus attachment relation.
Do not also install a duplicate lingering effect for Holy/Unholy Strength.

Then admit paid attached-recipient pumps: Firebreathing, Blessing and Holy Armor.
The source is the aura; the affected creature is a separate reference. Resolve
the recipient using the exact production capture/evaluation timing. Test source
removal or attachment change before resolution rather than assuming the
recipient is locked when the ability is announced. A resolved temporary pump
and an aura's live static bonus may have different survival behavior.

| Dependency | Required extension before its cards can join a full declared deck |
|---|---|
| Attachments | Cast/target/entry, visible relation closure, static contribution and illegal-attachment state-based handling |
| Triggers and counters | Public triggering/stack facts and production trigger replay; required for Wanderlust, Unstable Mutation, spheres and several monster creatures |
| Repeated/nonbasic mana sources | Correct ordered funding histories, readiness and ability choices; Llanowar Elves, Ley Druid, rituals and mana-changing effects exceed the current fixed one-unit-basic assumptions |
| Activation tracking | Public per-source/ability turn counts and permission lifetimes; Instill Energy and Dragon Whelp cannot borrow unlimited self-pump admission |
| Granted abilities | Stable public granting/source provenance and effective ordinal binding; do not assume a printed ordinal uniquely identifies an acquired ability |
| Knowledge | Public remembered source/capture facts across hidden moves/reveals; no private witness lookup |
| General continuous layers | Dynamic sets, control/type/ability changes, dependencies and noncommuting timestamp order |

These increments may proceed as separate owner-focused changes, but a profile
must admit each complete declared deck. Do not strip unsupported cards from a
monster recipe or silently drop effects to make a full-deck test pass.

## Bounds, ownership and acceptance

Keep the one-MiB observation/request/report envelope, 128-MiB dedicated-memory
ceiling and existing aggregate search budgets. Proposed additional bounds are
256 effect occurrences, four parts and eight semantic captures per effect,
1,024 aggregate parts, 2,048 aggregate captures/reference edges and 256
attachments. Existing combined 256 past-object and 256 stack-entry bounds still
apply; effect source closure shares them. Check counts and arithmetic before
allocating. Exceeding a bound reports a limit, never truncates a required effect.
Measure whole-deck peaks before adopting these as a released contract.

Proposed owners: `analysis/active_effects_profile.rs` for typed admission;
`projection_simulation_effects.rs` for viewer-safe export;
`analysis/simulation_effect.rs` and `simulation_effect_root.rs` for facts and
reconstruction. Extend existing payment/ability/mana/past owners instead of
creating parallel implementations. `vizier-magic-wire/src/wire/analysis_*` owns
new-version codecs; `proto/vizier/analysis/` owns frozen transport. GameCore,
dedicated WASM and TypeScript adapters negotiate the same next version.

Follow repository limits: Rust file target 800/hard 1,500 lines, function target
80/hard 200, at most seven parameters. Put large fixtures in named fixture files
with source/cardpack provenance. No budget exceptions or compiler dependencies
inside the runtime engine are necessary for this design.

| Gate | Concrete cases |
|---|---|
| Typed admission | Actual compiled Giant Growth/Dragon Engine/Frozen Shade; renamed equivalents; reject changed duration, tap/additional cost, hidden capture, tracked activation and unrepresented rider |
| Effect parity | Cast Growth and import after resolution; two pumps and mixed pump types; correct effective P/T, marked-damage survival, cleanup expiry, re-import before/after cleanup and future new-effect ordering |
| Source/reference privacy | Resolved spell source in graveyard; departed source closure; identical copies with different roles; allocation/timestamp-gap/hidden-order twins yield identical permitted bytes and translated actions; target leave/re-enter receives no old effect |
| Paid activation | Generic Engine and colored Shade costs; tapped/newly controlled source; two/three same-source abilities on stack; mixed spell/ability funding; pending selected sources and floating mana; explicit commit/cancel and live original-transaction binding |
| Construction and validation | Missing/extra captures, wrong descriptor/ordinal, unknown refs, duplicate effect IDs, invalid ordering/expiry and aggregate bounds fail without mutating live state; public-source witnesses conserve physical inventory |
| Auras | Holy/Unholy Strength without double application; aura on stack versus attached; target/source departure and illegal attachments; later Firebreathing/Blessing/Holy Armor source/recipient timing and additive pump expiry |
| Native/WASM | Fresh fixture directories and complete required-file manifests; exact permitted observation/search/action results and resulting live checkpoint parity; retained V8 rejection/ordinary Game compatibility; separate memory and stale-job rejection |
| Full-deck progression | First complete seeded decks using basics, admitted creatures, Growth, Engine/Shade and V8 interaction, both seats/ante/mulligan; then exact simple-aura decks; report every remaining admission blocker for each actual eight-foe recipe |
| Final monster gate | Run the unmodified frozen Adventure recipes once their dependency closures are admitted, paired seeds/seat swaps and fresh import at every decision; require completed duels, not successful card creation or a capped-turn draw |
| Performance/policy | Record import cost, memory, horizon completion, repeat-activation/payment cancellation counts and decisions to terminal at fixed budgets; report restricted-mode failures and any explicitly selected hybrid fallback separately |

Native tests belong beside the effect/profile/payment reconstruction owners;
wire tests beside `analysis_*.rs`; portable cases extend the existing fixture,
WASM/host/worker/session gates. Full-duel validation uses the production rules
and a fresh permitted root per decision. Shuffle both seats through the normal
game initialization path; grouped deck recipes are unordered inventories, not
library order. Verify that harness precondition before treating a completed duel
as tactical evidence. A hand-authored tactical state cannot
replace the real multi-turn deck tests, and a browser fallback cannot establish
independent-engine coverage.
