# Independent-search production-state coverage ledger

Status: active

Inventory and proposed interfaces, not implemented coverage.

10 September 2026. Implements the inventory step of
[generic production state](bot-generic-state.md). This is a map to production
owners, not another state model. Source paths below are relative to
`crates/vizier-magic/src/` unless explicitly qualified.

## Scope and classification

Examined the declarations in `state/topology.rs`, `state/entity.rs`,
`state/entity_effect.rs`, `state/entity_record.rs`, `state/region.rs`,
`state/evaluation.rs`, `game/in_flight.rs`, and the engine/checkpoint owners
listed below. Examined selected constructor and projection implementations.
This is not a completed audit of every transition reader or every nested
payload. A row records required work; it does not grant admission.

Use these classifications per fact, including nested references:

- **Public:** an explicit rule-visible fact, after production projection.
- **Recipient:** private information this recipient is entitled to receive.
- **Content:** derived from the pinned definition/program and authorized facts.
- **Sampled:** an independent assignment constrained by the recipient's knowledge
  and the declared prior. Never copied from the authoritative hidden record.
- **Unsupported:** no sufficient permitted representation or construction proof
  yet. Omission must reject the root, not supply zero or an empty collection.

Some fields require several classes. A public object count does not authorize
its identity; a visible effect does not automatically authorize every capture.
The live engine owns visibility classification. The importer validates the
result, but cannot recover information omitted by that boundary.

## Trigger occurrence audit

Native schema 5 now also carries ordinary triggered-announcement captures through
scoped object-reference closure and typed player/integer facts. The
[implementation details](bot-trigger-state.md#ordinary-trigger-capture-component)
distinguish public capture construction from linked/delayed histories, complete
root admission and portable/search integration.

The [trigger producer and reader audit](bot-trigger-state.md) traces queued,
stacked and yielded occurrences separately. Stable-root construction needs
permitted historical capture values and local identity/order bindings, not a
copy of the original event journal. Capture projection, occurrence binding and
full queue/stack import remain unimplemented. This finding narrows the next
construction work without adding a second trigger evaluator.

## State families and evidence obligations

| Production owner and fields | Permitted basis and reconstruction requirement | Required evidence / current gap |
|---|---|---|
| `state/topology.rs`: `MatchHeader`, participants, format/extension/content hashes | Content plus public topology; assign a fresh hypothetical match identity. Pin the actual format, not merely card definitions. | Wrong pack/format/extension rejects. Frozen V8 materialization uses standard two-player topology and current life as setup life; that substitution cannot support a mechanic that reads original starting life. `game/subgame_start.rs` reads the parent player's `starting_life` when constructing child topology; this is a rules-bearing gap, not only a display difference. The native `materialize_with_starting_life` extension now accepts complete public starting-life facts and stages current life separately. General seat/team/format topology and versioned root transport remain missing. |
| `MagicState`: root/instances, scheduler; `GameInstanceState`: parent, teams/rings, decision authority, regions/flows | Public topology where exposed; otherwise unsupported. Fresh local game/flow identities preserve relationships and authority. | Controlled-player decisions, departed turn player, teams, suspended parent/subgame and runnable-flow ordering need dedicated projection/import tests. Two-player support does not certify these states. |
| `MagicState`: directories, revision, next event/transaction/timestamp/trigger, event-chain hash | Fresh local identities and counters; never export private allocator state or authoritative chain hash. Preserve semantic equality/order relationships used by rules. | Renumbering tests must preserve timestamp ties and order, source intervals, trigger occurrences, event-relative predicates and future allocation safety. Raw counter replacement is not proof. |
| `MagicState.rng`; engine journal, initial state, idempotency | Independently seeded RNG; fresh local journal/fences. These private history records are not public roots. | Hidden RNG/order twins produce identical permitted roots. Repeated local commands and cancellation still have correct local fences. Historical hidden RNG position never enters the hypothesis seed. |
| `PlayerState` and `TeamState`: participation, starting/current life, counters, designations, unlimited mana, outside-game inventory, turn usage, failed draws, opening hand | Public/recipient/content/sample according to the rule and zone. Unknown history-bearing values are unsupported, not inferred from current life or hand count. | Starting-life consumers, loss/draw attempts, land/spell/attack usage, mulligan choices, outside-game selection and shared-life tests. Existing V8 counters/opening evidence covers only its explicit domain. |
| `TurnMachineState`, priority and flow stack | Public current part, priority pass order and permitted scheduling facts; map turn/step identity and relative epochs locally. Upcoming turns/phases, skips, cleanup iteration and normal-turn ring position require representation. | Cleanup repetition, extra/skipped parts, beginning-of-turn control and duration expiry. No guessed history from the phase label. |
| `CombatState`, attackers/blockers and damage-step state | Public assignments plus retained combat history: defender, declared/current relationships, origin, bands, became-blocked state, blockers seen and first-strike participation. | Leaving blockers must not restore unblocked damage. Multiple blockers, historical defender departure and repeated damage steps must survive reconstruction. V8's narrower combat replay is not general combat support. |
| `state/region.rs`: scope, containers, order, visibility, membership, identity epoch | Public counts/order only where visible; recipient knowledge for known positions; sampled hidden order and membership. Local identity epochs must enforce the same forgetting relationships. | Reveal/shuffle/reconceal tests, container identity, ordered public graveyards, owner/controller differences, no correlation to private slots. |
| `CardComponentState`, owner bindings, `Representation` and substrate | Content for definition; public/recipient identities; sampled hidden components. Preserve physical inventory counts, owner binding and incarnation relations only when authorized. | Tokens, copies, meld/merged cards, ownership changes and subgame component loans remain unaudited as independent roots. Never export presentation-origin deck slots. |
| `ObjectState`: location, role, counters, designations, provenance and creation/entry time | Public/recipient object facts plus content; fresh incarnation IDs. Provenance needs only permitted semantic edges, not authoritative lineage IDs. | Bounce/recast differs from the old incarnation; sources may retain old information while targets become illegal. Equal definitions cannot identify a physical successor. |
| `FaceState`, `CopyState`, copiable values | Content plus permitted face/copy provenance; hidden face assignments sampled where allowed. Current derived characteristics alone are insufficient. | Face-down/transformed/flipped/copy states require tests and explicit capability support. Do not replace printed stats with observed derived stats. |
| `PermanentState` and `DamageState` | Public status/damage; preserve relative control age, tap-state epoch, battlefield order, last attack turn, deathtouch sources and marked-damage time when observable/derivable. | A tapped/untapped/tapped interval differs from continuously tapped. Damaged pumped creatures must survive atomic construction; source-sensitive damage must retain provenance. |
| `SpellState`, `StackAbilityState` | Content program/ability identity plus permitted controller/source/announcement and captures. Preserve occurrence multiplicity, cast origin/method, locked cost and payment, including departed sources. | Repeated activations, triggered/reflexive abilities, copies, alternative costs, paid sacrifices and post-departure resolution. An effective ability ordinal alone cannot identify the original granted ability. |
| `StackChoices`, `TargetGroup`, `DivisionAssignment` | Reuse typed modes, variable IDs/values, target-group occurrence/restriction IDs, selected targets, division indexes and ordered objects after handle mapping. Public/recipient choice basis; hidden choices sampled only if constrained and reproducible. | X=0, zero targets, repeated targets when permitted, distinct groups, mode multiplicity, partial legality and order. Fireball computes shares in production; it is not an allocation-choice case. |
| `LockedCost`, `PaymentRecord`, `ManaUnit` | Content cost interpretation plus authorized locked choices and resource provenance; recipient mana order, sampled opponent order when hidden. Preserve restriction/rider IDs, snow, expiry and consumed sources. | Reconstruct jointly funded stacked announcements without charging twice, inventing mana or refunding historical expenditure. Changed effects after cost locking must not recalculate the historical price. |
| `DesignationState` on objects/players/teams/games | Public/recipient/content or sampled according to each designation's meaning; unsupported until its rule consumer and visibility are reviewed. Preserve multiplicity, slot, typed value, source and duration. | `game/activation.rs::append_activation_tracking` stores ability definition/source/turn markers on players. Once-per-turn/this-ability tracking and stored integer/text choices cannot default to absent. |
| `EffectState` continuous/query/replacement/prevention/delayed/scheduled variants | Content operation identity plus permitted occurrence, captures, source/controller, duration and relations. Sample genuinely hidden facts only with an explicit prior; otherwise unsupported. | Capture grouping/ranges, locked versus dynamic sets, spell-successor tracking, remaining shield/uses, scheduled armed time and delayed-trigger source policy need separate evidence. No generic effect importer exists yet. |
| Continuous layer parts and effective abilities | Content operations and dependency vocabulary; permitted relative timestamps/dependencies and captures. Reuse production characteristic/layer evaluation. | `game/activation.rs` recomputes effective granted ordinals; reconstruct grants/effects before translating actions. Copy/control/text/type/ability/P/T ordering and equal-time parts require parity tests. |
| `RelationState` and snapshots | Public/recipient relation endpoints after filtering: attachments, pairs, protector/goad/creator/combat relations; content interpretation and local mapped identities. | Aura recipient/source departure, illegal attachment SBA and zero-toughness enchanted creatures. Remaining relation kinds are not proven by attachment coverage. |
| `LastKnownState` | Respect explicit `VisibilityScope` and recipient grants; include only reachable permitted old-object information and relationships. Hypothesis-local hidden successors are sampled, never linked to a live hidden component. | Returned Sorcerer while its ability remains; bounced target/recast; sources with copied/granted characteristics and detached relations. V8 lethal-damage/graveyard witnesses do not cover owner-hand successors. |
| `ViewerKnowledge` controlled-player/object/component/region grants | Recipient-visible consequences plus permitted grant provenance/expiry; hypothetical other-player memory sampled from public history constraints. Production `KnowledgeMask` distinguishes existence, definition, face, characteristics, position, order and inspection. | Grant expiry, zone change, hidden-region epoch rotation, controlled-player access and remembered bottom cards. Exporting every player's live grant vector would leak hidden memory. |
| `PendingTrigger` and flow pending queue | Content program/ability plus permitted source/controller/captures, placement mode and relative causal occurrence. Raw private event IDs are not the interface. | APNAP placement, multiplicity and simultaneous triggers; source departure before ordering. Existing trigger-order visible offers do not reconstruct the pending queue. |
| `ExtensionRecord` / `RecordSchema` | Content schema/hash with per-field `RecordVisibility`; public/owner/controller/rule-defined permissions; private values require a supported hypothesis construction rule. | Required fields, nested/list bounds, reference remapping, tombstones and follow-zone retention. Schema visibility is necessary but not an importer; canonical private fields cannot simply be omitted. |

## Native source and target reference component

`analysis/semantic_references.rs` now owns native reference graph schema 5,
including the pinned cardpack hash that scopes its definition IDs.
It exports current stack roots, source edges, target group/selection order, and
the recursively reachable historical snapshots. Live references use existing
analysis handles; historical captures use a separate `SemanticSnapshotHandle`,
because a snapshot does not imply the source has departed. Snapshot handles
follow first permitted stack/group traversal; private LKI IDs are only internal lookup keys. The queue is iterative,
with identity reserved before traversing descendants. Shared references do not
duplicate an inventory card, and the output has no successor/component
edge to a card currently in a hidden zone.

`MagicEngine::semantic_reference_graph` starts fresh recipient bindings;
`SemanticPosition::references` uses that native session's current bindings.
Both use the production `stack_ability_source` visibility owner for historical
facts, including recipient scope, game scope and face-down refusal. Missing
required visibility rejects the component. Non-target `ordered_objects` choices are scoped rather than refused. The
visibility of an instruction's selection cannot be inferred merely from
whether its objects are visible, and it does not have to be inferred for the
player who made it: a stack object's locked choices are the additional costs
its announcer paid, set once from `AdditionalCostPlan`, so the controller is
the player the engine asked. The selection is exported to that recipient and
to no other, travels as `References.ordered` beside the target groups, and
rebuilds into `StackChoices::ordered_objects`. A departed object stays a
reference rather than a target, because a sacrificed permanent is the
ordinary case and is no legal target.

Tutorial 22 is what paid for the old blanket refusal. It puts Atog, Flying
Carpet, Jandor's Ring, Ornithopter and Sol Ring against an Ironroot
Treefolk, and one selection on the stack stopped its graph from exporting to
the very player who had made it, so the puzzle failed before any search. It
was the last puzzle of twenty-four the recipient sweep could not start, and
the sweep now solves all of them.

This removes the old profile's exact one-target/empty-choice shape restriction
from this new reference component. It does **not** remove any V8 admission gate.
The component deliberately does not claim full historical object state, effect
captures, complete cost-source/transaction construction, pending
cursor reconstruction or an information key. Those owners must join the same
references before the graph can initialize search. The existing native 256
stack/past-object, 64 target-group and target-position bounds are reused; a
portable combined-envelope budget has not been established for this component.

Schema 2 adds optional announcement choices: ordered modes, variable values,
target restrictions and divisions indexed by group position. Reconstruction
allocates fresh occurrence IDs, maps targets through independent local bindings,
and reuses production structural validation. It does not recheck historical
target legality or replay payment. Non-target ordered objects are carried for
the recipient that announced them.
Native Rust consumers must rebuild; there is no portable schema-1 codec or
stored payload migration. Frozen V8 and its portable schema remain unchanged.
Tests cover mode order, zero variables, repeated references, fresh occurrence
IDs, invalid divisions and bounds. A paid X=0 Fireball exports and reconstructs
its choices, then resolves through the production engine without repayment or
refund. This is not a complete announcement importer or nonzero-X proof.

Schema 3 adds historical paid costs using `LockedCost<SemanticCostSource>` and
`PaymentRecord<SemanticCostSource, SemanticPaymentEvent>`. The existing production
records now have default source/event type parameters; canonical engine types,
state hashing and codecs retain their prior concrete identities. Shared fallible
mapping preserves all fields, and both representations use the production
structural cost validator. No cost planner runs during reconstruction.

Object cost sources enter the same recipient-permitted reference closure.
Rule/format tags are retained; raw ability-instance provenance remains
unsupported. Payment-event handles are issued by permitted traversal, shared
across records, and separately listed in chronological order. Private event
numbers/gaps never cross the boundary. Reconstructors must bind these anchors
consistently into the independent engine; this is not a complete historical
event timeline or a certificate for arbitrary callback mappings.

Each pair permits at most 1,024 combined nested entries, with 64 variables; the
graph permits 1,024 payment-event anchors. Oversized payloads reject before
copying or reference callbacks. A nonempty payment without a supported locked
cost rejects. Native consumers rebuild for schema 3; there is still no portable
codec or stored migration, and V8 remains frozen.

Cost-reader audit for this step:

| Owner | What must survive / remaining work |
|---|---|
| `game/actions.rs`, `activation.rs`, `mana.rs` | Preserve historical locked requirements, choices, modifier records and paid units. Recomputing after a modifier changes would change the old price. |
| `state/validate.rs`, `graph_object.rs`, `content_validation.rs` | Share structural field checks; final local references, event ranges and pinned content still require full state validation. Structural validity alone does not prove a jointly affordable announcement history. |
| `game/query_mana_value.rs`, `query_numeric_target.rs`, `permanent_resolution.rs` | Retain `cost.chosen_variables`; later queries and permanent entry consume historical values. |
| `game/zone_move.rs`, `payment_search.rs` | Preserve paid mana riders and ordering; they affect later behavior and search policy. |
| `state/transition_apply.rs`, `game/query_context_references.rs` | Payment sources follow departed objects through snapshots. Locked-cost and immutable-snapshot payloads may retain an old `Live` incarnation. Native export now uses production `resume_information_reference` to find that exact incarnation's retained information, then applies recipient visibility. It never uses `current_reference` or component/lineage lookup to find a successor. |

Synthetic tests cover every locked field, mana restrictions/riders/snow, shared
and ordered event anchors, alternate private event gaps, malformed records and
nested bounds. The real X=2 Fireball test pays three Mountains, reconstructs the
choice/cost component in a fresh production engine using explicit fixture-local
bindings, then resolves through ordinary commands. Public battlefield placement
and normal cast metadata are fixture setup, not a general importer. Other
captures, root inventory/knowledge construction, historical source closure and
jointly funded stacked-announcement acceptance remain open. The full native
library gate passes 1,216 tests (933 MTG, 249 wire, 34 game-core). Evidence is
retained at `/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-semantic-costs-v1`.
Portable artifacts and deadline acceptance were not rerun for this unintegrated
native component.

Native reference resumption now shares `RulesQuery::resume_information_reference`
for cost, source and target edges. This closes the retired-cost-source gap without
changing production mutation/replay behavior or exposing a hidden successor.
The schema remains 3; only native construction coverage expands. Explicit
snapshot references keep their selected snapshot; no latest-snapshot substitution
is made for them. Unknown, private and foreign-game snapshots still reject.

The unchanged Power Artifact/Jayemdae Tome/Disenchant fixture first pays a reduced
activation cost, destroys the modifier, then exports and rebinds the cost source.
Both the original and independently owned mapped continuation draw one card,
keep the paid mana spent and retain tapped permanents. The fixture uses normal
spells, printed costs and production commands. Rebinding uses explicit test-local
snapshot/event bindings, not a general root importer. Allocation-history twins
export equal fresh graphs for both players, and recipient-only/private/foreign
snapshot checks preserve the visibility boundary. Full snapshot contents, cast
provenance, hidden assignments and cross-world history still require construction.
In particular, resumption does not make a private pre-cast snapshot public.

This follow-up passes 1,218 native library tests, workspace Clippy, architecture
and all 49 formatting roots. The retained failing regression and final checks
are at `/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-cost-source-resumption-v1`.
No portable artifact rebuild, deadline acceptance or general-root claim is made.

Schema 4 adds an optional activated-announcement component. Its standalone
cardpack pin, ability definition ID, owner and controller identify the public
announcement; it exports neither an effective ability ordinal nor a raw ability
instance, program or capture vector. Spells and triggered abilities have no
activated component. That absence is not a triggered-history reconstruction.

`game/activation_announcement.rs` now owns the existing production resolution
program and declared capture constructors. Live activation and native construction
both use these functions. Production mode validation is also shared through
`decision_modes::valid_choice`. Native export compares stored program/captures
with those derivable from pinned content, the permitted source and selected
target groups. Extra values, mismatched references, unsupported metadata and
excessive captures reject instead of copying opaque registers or private facts.

`LocalActivatedAnnouncement` contains only already-mapped source, choices, cost,
payment, instance and creation-event inputs. The constructor requires the pinned
pack and valid player/event bindings; it derives program/captures through the
shared owners and resumes local information references. It leaves target
incarnations unchanged, so a departed target can remain illegal even while its
information is retained. The caller still owns local identity/time placement,
staged installation and full state/content validation. This is not a generic
root importer, a grant-history certificate or a new activation/cost planner.

Regression coverage includes the real Sorcerer departure/fizzle cases and
Jayemdae Tome after its cost reducer leaves. A separate ante-enabled fixture uses
unchanged Bronze Tablet and Strip Mine to exercise declared source/target captures:
the target sacrifices itself before the first ability resolves. Additional tests
reject wrong packs/definitions/players/events/modes and unexplained captures.
The native schema changes from 3 to 4 require Rust consumers to rebuild; no
portable codec or stored migration exists. Frozen V8 and live event semantics
remain unchanged. Trigger causality/captures, broader historical object state,
grant/knowledge construction and full root/search integration remain open.

Verification passes all 1,222 combined MTG/wire/game-core library tests,
workspace/all-target Clippy, the card-scale architecture check and all 49 Rust
formatting roots. The final lint cleanup only shortens shared-helper imports and
adds a test statement terminator. Fixture provenance and check logs are retained
in `/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-activated-announcement-v1`.
These checks establish native component behavior, not portable parity or bot
strength acceptance.

The unchanged Unsummon/Sorcerer fixture exercises a departed source resolving
normally and a departed self-target becoming illegal. Source and target share
one snapshot when appropriate; otherwise unrelated hidden allocation/LKI history
does not enter the fresh graph. Native structural tests also cover grouped and
repeated references, request limits, private-snapshot refusal and a captured
source that remains live. The latter uses the production information-capture
constructor and validates the state before executing further production passes.
`state/graph_object.rs` requires an ability's representation and stack record to
agree on source, definition and instance. `game/stack_object.rs::ability` now
assembles both from one local `StackAbilityState` payload. Ordinary activated
and triggered ability creation use this constructor, as does the native
still-live-source snapshot construction test. Fresh object location, provenance,
timestamps and empty counters/designations have one owner; cost, capture and
choice interpretation remain with their existing production planners. Payload
references must already be mapped into the independent engine. This trusted
constructor is not permission to transport a live private `StackAbilityState`.
Full historical payload projection/mapping and staged installation remain open.
The shared-constructor follow-up passes the same 1,207-test library gate and
all required checks; its logs are retained separately at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-stack-construction-v1`.

Verification passes all 1,207 combined MTG/wire/game-core library tests,
workspace Clippy, architecture checks and 49 Rust formatting roots. Logs are
retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-semantic-reference-v1`.
This is native reference-component evidence, not a full root round trip,
portable codec/parity result, deadline result or browser integration.

## Pending execution is a separate capability

`game/in_flight.rs::InFlightAction` owns subject, flow address, actor, stage,
program evaluation, activated mana/special sources, previous selections and
rollback/revision/RNG fences. The semantic announcement and permitted selected
choices can cross the public boundary. The live `meta`, base hashes, private
RNG checkpoint, resume hash and evaluator registers cannot.

The examined `InFlightStage` variants are `EntryValues`, `TriggerOrder`,
`Modes`, `Variables`, `Targets`, `ObjectChoice`, `PlayerChoice`, `TapStateChoice`,
`TextWordChoice`, `ManaAbilityChoice`, `DamageOrder`, `ReplacementChoice`,
`ObjectGroupChoice`, `ComponentChoice`, `DiscardPlacementChoice`, and `Payment`.
Each adapter must preserve authority, cancellation, group/selection identity,
ordering and bounds. Visible forms live in `game/types.rs`; owner constructors
include `in_flight_entry_values.rs`, `in_flight_player_choice.rs`,
`in_flight_target.rs`, `in_flight_replacement.rs`, and
`in_flight_optional_untap.rs`. Enumerating a visible choice does not establish
the missing parent transaction.

Native semantic answers now cover `ObjectChoice` and `ObjectGroupChoice`
through their production request schemas. Shared bounded index enumeration
preserves ordered versus unordered selections. Staged library search projection
uses the existing `resolution_staged_spell::current_object_choice` owner and
active recipient/game/region checks, so eligible definitions accompany handles
without reading hidden identities in the bot adapter. This fixes continuation
visibility; it does not reconstruct the originating transaction.

Native scalar answers now cover tap-state selection, basic-land-type entry
choices and text-word substitutions. `game/decision_scalar.rs` consumes both
pending and visible production schemas; the native adapter retains semantic
target identity for tap/text answers and binds the current local request fence.
There is no card-specific branch. `game/command.rs` registers basic-land type
semantics from the pinned pack's land definitions: complete five-type choices
require those definitions, even if they are not in either deck. Generic content
admission must account for this dependency rather than silently dropping choices.

Native forced mana-ability answers now use the same recipient source mapping as
manual payment. `analysis/semantic_mana_choices.rs` canonicalizes the production
source offers by semantic object handle, effective ability ordinal and optional
mana kind, then rebinds the current request fence for `ChooseManaAbility`.
There is no cancellation in this production request. Selected sources disappear
from subsequent offers; the engine owns staged tap previews, final activation
and pool transfer. Effect-backed sources still require semantic effect bindings,
and effective ordinals do not supply historical granted-ability identity.
This executes a native continuation; it does not reconstruct its root cursor.

Native payment answers now bind ordinary sources and sacrifice selections to
production commands. `additional_cost.rs::payment_additional_costs_satisfied`
projects a current-recipient eligibility fact through the existing cost validator;
`analysis/simulation_actions.rs::Context` retains it alongside the corresponding
view and refreshes it after transitions. Empty offers alone do not imply a paid
cost. `project_payment` now preserves `pending_payment`'s cancellation policy,
including instructed casts. This is a local native continuation fact, not an
extension to the frozen V8 root or information-key contract. Special-effect
source identities and reconstructing paid cost/announcement history still need
the generic reference graph.

`state/evaluation.rs::ProgramEvaluation.requests` contains draw, discard,
source-choice and damage requests emitted **after** advancing the instruction
cursor. Reexecuting that instruction may duplicate an earlier effect or
reevaluate operands against changed state. Reconstruct a fresh hypothetical
transaction from a supported semantic origin and its permitted choice history,
then compare the resulting request; otherwise reject that continuation
capability. The generic public origin format and sufficient history for these
requests remain unresolved. Do not expose opaque continuation registers.

`state/topology.rs::ExecutionState` also covers running, awaiting-decision,
suspended-subgame, boundary-work and faulted states. `game/mod.rs::BoundaryWork`
holds a separate working state, events, observed triggers, frame, stage and
evaluation. An arbitrary work-yield is not a public settled root. Initial
implementation must distinguish settled roots, reconstructible decisions and
unsupported mid-work roots; it must not report the latter as complete leaves.

## Effect construction reader audit

`game/semantic_setup_effect_tests.rs` establishes a narrower, useful fact:
trusted **already-local** historical effect payloads need no new installation
constructor. This is not permission to export live `EffectState` records.

| Examined reader/owner | Consequence for the generic graph |
|---|---|
| `state/event.rs::create_effect`, `state/event_journal.rs::EventTransaction::commit_with` | The existing reducer installs typed occurrences; structural validation runs after the batch. Predicting all effect IDs before staging permits forward/cyclic dependency references in one batch. Missing references roll back the batch and poison setup. |
| `state/validate_effects.rs` | Preserve capture ranges, part membership, same-game dependencies, conditions and positive remaining capacities. These structural checks are necessary but do not establish recipient visibility or historical creation provenance. |
| `state/content_validation.rs::validate_pinned_content` | Validates pinned program IDs and content-backed captures. It does not prove that an arbitrary effect operation/capture layout is authorized by that program. A recipient importer needs a verified occurrence descriptor; a raw typed record is not sufficient admission evidence. |
| `state/characteristics/layer_order.rs` | Uses part capture slices, dependencies and read/write sets; orders by layer, timestamp, effect ID and part index, with timestamp fallback for dependency cycles. Equal timestamps therefore also require preserved semantic tie order; arbitrary new effect allocation order is not equivalent. Raw authoritative IDs must not become the public solution. |
| `state/characteristic_effect_index.rs` | Candidate indexing distinguishes locked, spell-successor and per-part recipient sets. A flattened target list can apply a part to the wrong object. |
| `state/characteristics.rs::duration_active`, `game/state_based.rs` | Turn deadlines refer to a particular game/flow/turn; continuous tapped intervals compare exact tap epochs and conditions. Restarting a historical interval can revive an expired effect. |
| `game/prevention.rs::apply_persisted_prevention` | Uses remaining shield capacity and emits production updates/removal; recreating the original printed shield changes subsequent damage. |
| `state/transition_apply.rs::update_effects` | Distinguishes ordinary locked references from spell-to-permanent tracking, updates source/capture references to last-known records, and removes expired occurrences. General retained-source and successor import remains separate work. |

Regression evidence covers reversed installation versus timestamp order,
per-part recipients with distinct captures supporting a zero-toughness creature,
cyclic dependencies, rollback on dangling references/ranges, spent shields,
expired versus current tap intervals, and a deadline crossed by ordinary
priority/combat-declaration commands. Restore and future transitions supplement
payload equality. Replacement, query, scheduled and delayed-trigger historical
payloads, complete occurrence provenance, semantic tie order and recipient
projection/remapping still need their own proofs.

## Existing construction seams

| Owner | Reusable implementation | Boundary limitation |
|---|---|---|
| `game/setup.rs::new_with_topology`, `new_with_semantic_opening` | Production topology, components, regions and opening state with independent seed | Fresh-game setup, not arbitrary midgame import. Native `analysis/semantic_materialize.rs` now supplies explicit starting life to this owner; `materialize.rs` stages current life afterward. `projection_simulation_setup.rs` exposes only the active game's public starting-life fields, not a setup checkpoint. Full topology and other original resources remain unrepresented. |
| `game/semantic_setup.rs::SemanticSetup`, `analysis/materialize.rs::place_all`, `placement_request`, `install_public_state` | Fresh-engine-only staged initialization using production event construction, reducer transactions, per-stage structural validation, final pinned-content validation and one ordinary boundary | Objects, timing and sampled mulligan memory now share this builder. A failed stage poisons construction; no intermediate engine is released. Each stage must still be structurally valid. Preallocated effect identities and cyclic effect dependencies work when all occurrences are installed in one existing batch; general cross-family reservation remains unfinished. Remaining stack/payment/effect history reconstruction still uses the frozen profile's replay helpers. |
| `game/effect_creation.rs::push_continuous_effect`, `push_created_effect`, `effect_duration` | Typed compiled effect/capture interpretation and production mutation creation | These create new occurrences at current time. These are live-creation planners, not historical importers: controller legality and mana-value captures can depend on current state. Historical typed `EffectCreated` payloads already install through `SemanticSetup` and the canonical reducer without replaying these planners. Native construction tests preserve timestamps, capture groups, conditional intervals, turn deadlines and remaining shield capacity. Producing recipient-safe payloads and mapped references is still missing. |
| `game/permanent_resolution.rs::commit_permanent_entry`, `game/aura_resolution.rs::attachment_event` | Permanent-entry and attachment planning | Normal entry may trigger rules actions; importing a preexisting permanent must not fabricate an ETB or rerun historical costs. Extract common construction/validation, not new bot rules. |
| `state/transition_apply.rs` | Zone-change application, successor/component handling, relation/record/knowledge/combat remapping | Actual rules transitions, not an unrestricted identity installation API. Reuse validation and typed mapping while distinguishing setup from historical play. |
| `game/knowledge.rs::objects_mutations_with`, `moved_objects_mutation_with`; `analysis/simulation_memory.rs::install` | One production grant constructor accepts typed fact masks and lifetimes; live mulligans and hypothetical memory share `ObjectKnowledgeSpec::SELECTED_POSITION`. The reducer validates staged grants. | The memory installer still infers bottom-card memory within its admitted history basis only. A recipient-safe general grant graph, semantic source/duration remapping and explicit sampled memory constraints remain missing. Constructor reuse does not admit other live knowledge. |
| `game/projection.rs::project_with`, `game/projection_knowledge.rs`, `vizier-engine/src/projection.rs` | Existing recipient filtering, issued/revoked handles and epoch rotation | Full `MagicView` is a decision/presentation projection, not a complete root. Native `analysis/semantic_position.rs` now retains these projections across completed commands, revokes stale live-action bindings and allocates without reuse. Retained-source closure and generic information keys remain missing; semantic export must independently cover every retained relationship. |
| `vizier-magic-wire/src/scenario.rs::build_engine` | Test scenario selects production fresh-game constructors | Despite `mtg-complete-state-v2` naming, setup here is decks/opening/life followed by commands. It is not a generic current-state constructor; do not add a runtime dependency on the wire test runner. |
| `vizier-magic-wire/src/wire/checkpoint.rs::decode_checkpoint_bytes` and `MagicEngine::from_serialization_record` | Trusted complete checkpoint/content/fence validation and restore evidence | Private transport includes initial/current state, journal, idempotency, in-flight and boundary work. Reuse validators and test cases internally; never turn this format into a recipient root or sanitize it by deleting a few fields. |

## Proposed typed interfaces and implementation checkpoints

These names describe proposed responsibilities, not available APIs or committed
schema numbers. Keep implementation in the engine's production/export/import
owners; the search layer should see a position and engine-provided choices.

1. **Semantic root export:** recipient, pinned content/format, public topology,
   observations and explicit missing-capability result. Use snapshot-local typed
   handles for live objects, departed occurrences, components where permitted,
   effects, relations, announcements and causal/order anchors. Never reuse raw
   `ObjectId`/`EffectId`/event sequence/lineage as public handles. Keep live-target
   identity distinct from retained source information.
2. **Hypothesis completion:** fill hidden assignment/order and allowed memory
   constraints, preserving every component count. Validate all required fields
   as known, content-derived or explicitly sampled before construction. This
   stage cannot silently drop unsupported hidden rule-bearing records.
3. **Construction plan:** preallocate fresh local identity maps and a bounded
   typed dependency plan. Preserve timestamp equivalence classes and partial
   order against turn/tap/entry anchors. Reserve all occurrences before resolving
   cycles among references. Reject unresolved dependencies, impossible order or
   ambiguity that affects a rule consumer.
4. **Atomic installation:** reuse production constructors/reducer validators
   to install simultaneous objects, attachments, effects, designations,
   knowledge and announcement facts before state-based actions. Distinguish
   initialization events from historical spell/ETB/activation events. Validate
   structural state, pinned content, references and resource conservation, then
   establish the supported decision/boundary using production continuation
   machinery. No catch-all public `MagicStateRecord` setter.
5. **Choice and dispatch mapping:** derive fresh visible offers after installation;
   map complete engine choices through snapshot-local handles and semantic group
   identity. Issued decision IDs/revisions are local fences, not equality across
   sampled worlds. Compare permitted choices before coupled reversible planning.
6. **Capability evidence:** version the public schema separately from frozen V8.
   Each family advances only after projection noninterference, import/export,
   legal-choice and subsequent transition tests. Keep current definition-gate
   diagnostics until the replacement can fail closed on every missing state
   capability and hidden declaration dependency.

## Evidence plan and explicit open work

Existing tests are starting points, not proof of this proposal:

- `analysis/simulation_*_tests.rs` covers narrow inventory, memory, mana,
  payment, stack/source/target, combat and opening behavior.
- `vizier-magic-wire/src/wire/checkpoint_*_tests.rs` covers trusted continuation
  restoration, including staged spells, evaluated draw/discard/damage,
  replacement, simultaneous damage, target groups and source departure.
- `state/game_*_tests.rs`, `validate_knowledge.rs`, `validate_effects.rs`,
  `validate_pinned_content` and production zone-change validators own invariants
  to reuse. Validation alone does not establish observation equivalence.

For each new capability use an independent hypothesis consistent with the
permitted root, compare immediate legal choices and several future production
transitions, and pair hidden twins differing in allocation/order/private
history. Include malformed handles, duplicate occurrences, wrong temporal
order, expired grants, stale targets, missing captures, false resource refunds
and all bounds/work-yield paths. Intermediate invalid construction states must
never run SBA. Run retained V8 rejection/parity, then fresh-root complete-deck
duels, portable parity, envelope/memory/deadline gates and optional browser
dispatch. Definition audit success remains insufficient.

Open inventory work: enumerate transition readers for every designation kind,
replacement/query/delayed/scheduled effect and record schema; complete nested
subgame/ownership/multi-component mapping; establish public observability of
all historical cost and continuation operands; audit boundary trigger capture
and evaluator request lifetimes. These families were identified but not fully
traced in this bounded inventory. They remain unsupported until that work and
the associated construction evidence exist.

## Historical characteristic component

Native reference schema 6 retains the selected permitted snapshot’s production
`CurrentCharacteristics`: name, colors, type line, ability and keyword identities,
controller, power/toughness/loyalty/defense, and ordered text substitutions.
`projection_stack::stack_ability_source` remains the visibility owner; export
uses its frozen historical value rather than querying a current successor.
The existing pinned-content characteristic validator is shared with export.
The production snapshot structural validator is also shared: ability and keyword
identities must be unique, and the controller must belong to the relevant game.
The earlier schema-6 component test incorrectly accepted duplicate abilities;
that expectation is corrected. Repeated ordered text substitutions are retained.
Collection lengths are bounded together to 1,024 before copying or validation.

The real Giant Growth → Sorcerer activation → Unsummon regression preserves
4/4 historical characteristics while the returned card is 1/1. It checks both
recipients, source preservation and normal subsequent ability resolution. The
existing hidden-allocation twins compare the extended graph. This does not
reconstruct the historical object role, counters, relations or knowledge scope.
`ObjectInformationCaptured` requires a matching live permanent and canonical
visibility/relations; it cannot be treated as an arbitrary retired-snapshot
import event. General graph construction must preserve those additional facts
and map an independent local incarnation before using production construction.

Verification: all 1,241 required library tests, three focused characteristic
tests, workspace Clippy, card-scale architecture and 49 formatting roots pass.
Native evidence is retained in
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-snapshot-characteristics-v1`.
No portable rebuild, full-deck admission or deadline acceptance is claimed.

Structural-validation follow-up: all 1,242 required library tests pass, including
the four characteristic regressions, as do workspace Clippy, architecture and
49-root formatting. The full-engine regression uses a real catalog ability;
keyword uniqueness is checked independently of catalog membership through the
shared structural validator because this small fixture has no keyword entries.
Evidence: `/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-snapshot-structure-v1`.

## Permanent history mapping

`PermanentState` and `DamageState` now parameterize their identity fields with
production types as defaults. `entity_permanent_mapping` supplies the shared
fallible transformation for independently bound object references, timestamps,
events and turns. It retains marked damage and deathtouch-source order, base
controller, tapped/phased status, controlled-since/tap-epoch/battlefield timestamps
and optional last-damage/last-attack anchors. It does not infer summoning sickness,
restart continuous tap intervals, erase damage, or replay attacks.

The caller must provide common mappings that preserve equality and relative
order across the entire graph, including turn starts and effect lifetimes.
These local field transformations do not supply recipient visibility, graph
bounds, scope checking, or an independent inventory. The native reference schema
remains 6 because it does not yet export this permanent-history component.
Default production payloads, the normal reducer and portable codecs are unchanged.

Verification: three focused mapping tests cover fresh bindings, equal timestamp
anchors, absent optional history and rejected mappings without input mutation.
All 1,245 required library tests, workspace Clippy, architecture and 49-root
formatting pass. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-permanent-history-mapping-v1`.
These are field-construction tests, not full public-root or portable acceptance.

## Native permanent history projection

Native reference schema 7 adds optional production permanent state to historical
snapshot nodes. The existing scoped reference closure maps damage sources,
including cyclic/shared snapshots, and the production permanent mapper retains
all scalar and history fields. Timestamp/turn bindings expose identity plus
relative order and include public current-turn/turn-start anchors. The private
current timestamp cursor is used only to reject future anchors, never exported.
The native `payment_events` field becomes `event_order`, shared by payment and
damage records; `SemanticEvent` also names the existing event-handle type.

There are at most 1,024 damage sources per permanent and 1,024 handles per time/
turn namespace, in addition to existing graph/event limits. History from a turn
beyond the current active flow fails closed until cross-flow binding is modeled.
Construction callers must map these shared orders into independent local history
before using the existing permanent mapper. This is not a complete historical
object: counters, designations, representation, location, relations and other
root components remain required. No portable codec or V8 change is included.

The preexisting Sorcerer twin fixture now explicitly anchors initial battlefield
and untapped-interval timestamps to turn start. Previously it assigned them from
the allocator after optional private library churn, inadvertently changing their
equality with turn start. That was sufficient for the older identity-only graph,
but not equal public history. The equality assertion remains unchanged; raw
state hashes still differ. A separate cursor-only perturbation also verifies
that unused private timestamp/event gaps do not affect the expanded graph.

Verification: all 1,249 required library tests pass, including four new history
regressions and the existing reference/hidden-allocation cases. Workspace Clippy,
architecture and 49-root formatting pass. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-permanent-history-graph-v1`.
Full-deck admission, independent root equivalence and portable acceptance remain
open; these native components have not changed the frozen V8 profile.

## Historical relation projection

Native reference schema 8 adds bounded historical relations using production
`RelationSnapshot` and `RelationEndpoint` types parameterized only at object
identity. Their fallible endpoint mapper retains the production relation kind.
The exporter shares `relation_endpoints_match` with full graph validation; all
currently defined relation kinds permit object and/or player endpoints only.
Other endpoint families reject before any raw component/region/effect identity
can enter an observation. Source visibility still comes from the existing
snapshot projection owner.

Every relation must touch its owning snapshot object, whose endpoint binds that
selected snapshot even while the object remains live. Other objects use the
existing exact-incarnation reference closure. Direction, list order and repeated
occurrences remain intact, with a 1,024-record bound before mapping. Historical
relations are information records: export does not recreate a current attachment.
The local mapper does not authorize a complete root or supply local incarnations.
Counters, designations, location/representation and the rest of the graph remain
required before historical objects can be installed generically.

Verification: a real departed Power Artifact retains its Tome attachment while
the paid ability resolves normally. A captured still-live Aura binds its selected
snapshot, not its current identity. Separate malformed cases reject hidden or
foreign endpoints, wrong kinds, self-loops, unrelated relations and oversized
lists; typed perturbations retain direction, order and repeated occurrences.
All 1,253 required library tests and four final focused tests pass, together with
workspace Clippy, architecture and 49-root formatting. Native evidence is at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-historical-relations-v1`.
No complete-root, full-deck, strength or portable acceptance is implied.

## Historical counters and remaining stored-choice work

Native reference schema 9 retains the production `CounterBag` on each permitted
historical snapshot. Export shares the existing bag validator, rejects zero or
negative entries and bounds the bag at 1,024 entries before validation/copying.
It preserves engine counter identifiers and quantities without a parallel counter
model. Ordinary counter events can install those facts in fresh `SemanticSetup`
before boundary processing; a returned successor's empty bag cannot replace the
historical source's counters.

Stored choices still require construction work. `DesignationState` carries an
occurrence ID, kind/slot, typed value, rules source, timestamp and duration.
`query_context_runtime` delegates historical basic-land and integer queries to
`basic_land_type_choice` and `stored_integer`, which read the selected snapshot's
ordered designations. The current producers also include entry color/player
choices, activation-use markers and phasing's last-available-information link.
A scalar-only copy would lose duration/source closure and object references.
Those records need complete shared identity/duration mapping and visibility
admission; counters do not establish that capability.

Verification: a fixture initializes three +1/+1 counters through production
events before the atomic boundary. After ordinary activation and Unsummon, the
snapshot retains those counters and 4/4 characteristics while the returned card
has no counters. An independently initialized fixture stages the exported bag
and derives the same power/toughness through production rules; this is component
construction, not full-root equivalence. Invalid/oversized bag tests share the
production validator. All 1,256 required library tests, workspace Clippy,
architecture and 49-root formatting pass. Native evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-historical-counters-v1`.
No portable, full-deck or performance acceptance is claimed.

## Duration and designation construction mapping

Production `Duration`, `TurnIdRef` and `DesignationState` now parameterize only
binding-bearing fields with the existing engine types as defaults. Their shared
fallible mappers preserve all nine duration forms and all designation fields.
The duration scope callback receives the complete game/flow/turn tuple, avoiding
collisions between identically numbered flows in different game instances.
No new lifetime evaluator or stored-choice rules implementation is introduced.

`state/characteristics.rs::duration_active` reads exact tap-epoch equality,
scoped turn equality/order, the target player/step, source existence, remaining
uses and the `next_event <= deadline` comparison. In particular `UntilEvent`
needs remaining event distance. The current relative payment/damage event order
cannot alone represent that duration; public admission must reject or obtain a
permitted complete fact rather than fabricate an anchor. No ordinary game
producer of `UntilEvent` was found in the examined game sources (the projection
regression uses it for a knowledge fixture). Codec/state support is not evidence
of recipient authorization for an arbitrary deadline.

The mappers are local construction building blocks. They do not export stored
choices or durations yet, resolve arbitrary typed-value visibility, assign
public occurrence identities or establish complete graph/knowledge construction.
Native reference schema 9 and the frozen V8 boundary remain unchanged.

Verification: five focused tests cover all duration forms, joint scope mapping,
missing bindings, designation provenance and real production mutations. In two
independently initialized fixtures, remapped tap intervals stay expired after
retapping and remapped event deadlines retain their remaining event distance.
All 1,261 required library tests, workspace Clippy, architecture and 49-root
formatting pass. Native evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-duration-designation-mapping-v1`.
This is construction evidence, not a public duration/choice admission contract
or a complete-root, portable, latency or strength result.

## Historical stored-choice projection

Native reference schema 10 adds historical designation containers. Each record
uses the shared production designation, duration and typed-value mappers and the
existing graph/content validators, with a 1,024-record bound before mapping.
Known value shapes are chosen land type, color, player or integer, an activation
marker's pinned ability identity, and phasing's explicit last-known link. Unknown
tags/shapes reject; semantic typed values use an uninhabited component parameter,
so private physical component IDs cannot appear. This is a state-kind boundary,
not a card-name or instruction-pattern dispatch table.

Occurrence handles are local to the ordered container: private numeric IDs are
not exposed, duplicate native IDs reject, and order/slots are retained. Sources
use the existing scoped cost-source mapping; values and duration sources use
exact-incarnation reference closure. Duration game/flow fields are unit values
meaning the explicitly selected active scope; other scopes and event-count
lifetimes reject. Shared timestamp and turn namespaces preserve deadline and
interval relationships. Activation markers currently originate on players;
this snapshot component does not yet project live player designation containers.

The current entry-choice producers store public typed choices with permanent
lifetimes; stored-integer mutation retains its source, and phasing retains an
information link. The graph is not a complete root or permission to serialize
arbitrary private register values. Historical provenance not admitted by the
shared graph validator remains a missing capability, as do complete live-object/
player roots, global construction, knowledge constraints and portable search.

The regression plays the unmodified Shapeshifter entry choice, selects six,
and bounces it while Lightning Bolt still targets its old incarnation. Both
recipients retain the chosen integer in the selected snapshot. A separately
initialized engine stages that mapped choice through production setup and
computes power six/toughness one through its normal rules queries. Private
occurrence renumbering preserves the graph; malformed tags, value shapes,
event deadlines, duplicate identities and excessive containers reject.

Verification: two focused regressions and 1,263 library tests pass (980 MTG,
249 wire, 34 core); workspace Clippy, architecture and formatting checks pass.
Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-historical-designations-v1`.
This is native component construction evidence; complete-root admission,
portable execution, latency and playing strength remain separate gates.


## Historical representation and copy provenance

Native reference schema 11 replaces the snapshot's card-only definition field
with `SemanticCardRepresentation`, a specialization of production
`CardLikeRepresentation`. There is no parallel card/copy rule model. The shared
mapper preserves physical/token/virtual substrate kind, component arrangement,
face/orientation/cast method and optional captured copy values. Copy and token
creator references enter the existing permitted incarnation closure; established
copy times and virtual creation events enter shared history/order namespaces.
All component handles are local to one ordered representation, including repeated
arrangement references; they carry no private component IDs, origin deck slots or
cross-snapshot/current-card linkage. This is representation, not complete physical
inventory or merged-card ownership reconstruction.

Producer/reader audit for this step:

- `game/copy_entry.rs::prepared_copy` derives production copiable values, applies
  declared copy exceptions and stores the selected source and current timestamp.
  It does not copy a temporary pump into the base values.
- `game/copy_spell.rs` constructs a virtual `SpellCopy` substrate with a creation
  event and captured copy payload. Other virtual kinds remain distinct.
- `state/characteristics.rs::copiable_values_for_object` reads captured copy
  values first, otherwise the pinned card face or token definition. Effective
  characteristics cannot substitute for this representation.
- `state/transition.rs` captures the full old object on departure and constructs
  a fresh successor through the normal zone-change owner. Old copy data does
  not imply the returned card is still a copy.
- `state/validate.rs`, `graph_object.rs` and `content_validation.rs` now share
  their existing arrangement, copiable uniqueness and content validation with
  native mapping. Shared content validation also pins a meld arrangement's
  result definition, which was previously unchecked. Source/anchor mapping
  rejects unavailable or future facts;
  face-down historical sources remain outside the disclosure boundary.

The combined component and copiable collection bound is 1,024 before validation
or copying. Shared default identity parameters preserve ordinary production
records and codecs. Consumers of native schema 11 must rebuild; frozen V8 and
portable artifacts are unchanged. Full locations, creation/entry provenance,
physical inventory and knowledge constraints, effects, complete root admission
and search still require integration and acceptance evidence.

Native recipient binding shares the existing visible-fact sorter while accepting
explicitly projected token identities and public stack occurrences with no
printed card definition. The latter retain an unknown content identity and their
public stack position; no card identity is fabricated. Frozen V8 binding still
rejects these forms, and face-down battlefield binding is unchanged. This lets
normal native continuations reach token history for graph projection without
widening the old profile or declaring token inventory/root support.

The unmodified Clone/Sorcerer/Giant Growth/Bolt/Unsummon regression copies the
creature's 1/1 base values while its current characteristics are 4/4, then bounces
Clone with Bolt still targeting its old incarnation. A second branch also
bounces the original template. Both recipients retain the right distinct copy
and effective values and the correct live/retired source edge. A fresh independent
engine maps the representation through atomic production setup, retains Clone's
printed identity and activates its copied ping ability to deal one damage. The
returned original Clone has no copy state, and the original targeted Bolt fizzles.
This is representation construction through explicit fixture bindings, not a
complete game-root round trip.

The Hive regression creates and bounces a real token under another spell. Its
historical representation remains a token with a permitted creator edge and no
physical components. Mapper tests retain all substrate/arrangement/virtual kinds
and face/copy fields. Container-local renumbering and the exact 1,024/1,025 bound
are checked; hidden copy sources, future copy anchors, face/content forgery,
duplicate copiable abilities and invalid arrangements reject. Synthetic mapper
cases do not establish playable merged, melded or every virtual-object root.

Verification: all 1,268 library tests pass (985 MTG, 249 wire, 34 core), including
five new representation regressions. Workspace Clippy, architecture and all 49
Rust formatting roots pass. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-historical-representation-v1`.
Portable, complete-root, default deadline and strength acceptance remain open.


## Historical location binding

Native schema 12 adds each reachable snapshot's `SemanticLocation` and a table
of its referenced region/container configurations. `ObjectLocation` and
`RegionScope` retain native identity defaults while allowing mapped region,
container and flow types. Container callbacks receive the original region as
well as the container ID: equal container IDs in different regions are distinct.
The production `RegionConfiguration` and `RegionContainerConfiguration` extract
static rules from region state; `state/build.rs` now uses the same empty-region
constructor as independent topology setup. Ordinary state fields/codecs remain
unchanged.

The shared configuration validators preserve region kind/scope restrictions,
player/team/flow existence and the prohibition on stack containers. Historical
role/location consistency uses the existing production role/zone predicate.
Only the selected active flow is represented by a unit scope; another flow
remains unsupported. The table includes referenced containers only and carries
no memberships, hidden object order, private arena IDs or identity epochs.
Configuration fields have no production mutation path in the examined owners;
card moves and region shuffle/reorder events change contents/epochs separately.

`SemanticLocations::bind_existing` matches a supplied independently initialized
topology by exact static configuration. All matching must be unique and injective;
unknown, zero/duplicate and ambiguous bindings reject. It does not guess among
identical containers using private arena order. Such topology needs an additional
permitted identity binding before root admission. Export and binding limit total
referenced nodes to 1,024; matching also bounds local region counts and searched
container collections. Returned local handles allow normal production zone
construction, without interpreting membership or knowledge as empty.

Timing audit remains incomplete: `state/transition.rs` sets new incarnation
creation/entry timestamps and retains snapshot observation events. The examined
live/historical graph validators check their bounds/order; object-information
capture also checks the observation event, and departure stores it on removed
records. These findings do not authorize serializing private creation history.
Those fields/provenance, full locations for live objects and announcements,
public topology, inventories and knowledge still need their construction
contract. This location component does not substitute defaults for those gaps.


Five regressions cover a real departed source's battlefield location, fresh
production setup followed by a normal zone move, separate player/flow scopes,
private membership/epoch perturbations, container identity reused across regions,
changed local container allocations, ambiguous/duplicate/zero/missing bindings,
total metadata limits and historical role/zone forgery. Configuration/mapper
checks retain static rules and pass region scope into container rebinding.
Synthetic containers establish metadata binding, not playable custom-container
root support. The original engine remains unchanged.

Verification: all 1,273 library tests pass (990 MTG, 249 wire, 34 core), including
the five new location tests. Workspace Clippy, architecture and all 49 Rust
formatting roots pass. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-historical-locations-v1`.
This is native location construction evidence; complete-root, portable,
default-deadline and strength acceptance remain open.


## Historical snapshot versus incarnation identity

Native reference schema 13 gives each retained snapshot a separate exact
incarnation identity. `SemanticIncarnation::Present` binds to the currently
projected same object; `Departed` uses a traversal-local handle shared by all
selected captures of that ended public incarnation. Two captures remain two
snapshot handles, even if their underlying incarnation is equal. Neither kind
links to a card's current physical successor. Distinct same-definition objects
receive distinct incarnation handles, and private allocator values never appear.

Examined readers establish why this is required:

- `state/last_known_store.rs` indexes retained information by exact `ObjectId`,
  allowing multiple selected snapshots with one latest-information index.
- `state/object_information.rs::incarnation` resolves live and selected snapshot
  references to exact incarnations; phasing validation checks that a snapshot
  and the unavailable permanent share that identity.
- `game/query_context_runtime.rs::object_was_blocked_by_exactly` compares these
  incarnations when matching retained blockers; making every snapshot a distinct
  object would change the answer.
- `game/triggers.rs` and concession resolution use the shared incarnation helper
  for stack continuation. Resolving-stack validation also distinguishes a retired
  incarnation from one that is still live.
- `game/query_context.rs::object_reference_matches` separately compares physical
  lineage. That is a different relationship and is not supplied by this component.

The disclosure owner still checks recipient/game scope and face-down refusal.
`VisibilityPolicy::requires_identity_epoch` now owns the existing projection
boundary predicate; projection behavior is unchanged. Incarnation grouping uses
only locations whose static public policy does not require that epoch. A current
alias must also have a recipient binding and the same location. Other histories
fail closed: LastKnownState contains no capture-time recipient identity epoch,
and raw engine IDs are not permission to infer forgotten associations. Current
ordinary non-permanent captures arise on zone departure, while repeated
object-information capture is a permanent/phasing path. This implementation does
not rely on producer-specific exclusivity to authorize obscurable histories;
permitted observation/capture evidence remains a required extension.

Public configuration is static in the examined production region owners. The
new mapping rejects inconsistent same-incarnation locations and foreign object
scopes, and bounds departed bindings with the existing 256 historical-node limit.
This is exact incarnation identity, not physical inventory matching, historical
object installation, a complete root or a cross-world information key.


Four regressions capture one public permanent twice through production events,
change its tap state between captures, and verify both current and departed
incarnation equality while preserving distinct snapshot contents. Identical
Island cards remain distinct, and real bounce/allocation-history branches expose
no alias to the returned physical successor. Visibility-policy and private-grant
cases reject; a real private-hand departure confirms that permission to read a
snapshot does not itself supply general identity-continuity evidence. The tests
also compare the production incarnation helper and retain the parent engine.

Verification: all 1,277 library tests pass (994 MTG, 249 wire, 34 core), including
the four new incarnation regressions. Workspace Clippy, architecture and all 49
Rust formatting roots pass. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-historical-incarnations-v1`.
This establishes the public identity component, not private continuity,
physical-inventory binding, fresh full-root construction, portable search,
default-deadline or strength acceptance.


## Live public battlefield object component

Native reference schema 14 adds `battlefield` rows of the same generic
`SemanticObjectState` used by retained snapshot identities. Live rows bind the
current recipient handle; snapshots retain selected capture and incarnation
identities. The exporter shares location, representation/copy, characteristics,
counter, designation, permanent/damage, relation and announcement mapping.
Timestamp, turn, payment/damage event and location namespaces cover both paths.
Live references can enqueue retained captures before iterative closure runs.

Enumeration begins with `Context`'s recipient battlefield projection. Full
metadata requires an active-game public battlefield region, a permanent role,
no container and a face-up representation checked through production source
visibility. A definition-visible handle alone does not admit private metadata.
This exports no hand/library inventory and does not follow a departed object's
physical successor. Public components remain bounded by their existing limits.

`state::transition::relation_snapshots` remains the single attachment/combat
capture owner. Live export borrows native object data and current production
characteristics; it does not clone an `ObjectState` into a fabricated historical
record. Before invoking capture it bounds global relations and selected-game
flows to 1,024 each, and combined blocker/attacker entries to 1,024. Relation
endpoint mapping shares structural validation with historical export; a live
self endpoint maps Present while a selected snapshot maps Snapshot.

Evidence covers separately initialized counter state followed by actual ping
resolution, parent preservation, both-recipient hidden-allocation twins, live
Aura endpoint bindings, and a live Clone retaining its copied values while its
pumped template departs. Rejection tests exercise oversized counters and rows,
private/owner-only/top-public region metadata and face-down representation.
The Fireball hidden-churn fixture now anchors preexisting public battlefield
and tap timestamps to the same turn start in both twins; previously it changed
those public facts along with private history.

Effective characteristics do not replace the effects that produced them. Full
live object provenance, other zones and players, topology, effect and pending
transaction construction, independently sampled knowledge, shared information
keys/search, portable parity and unchanged full-deck duels remain outstanding.
No frozen V8 admission, default policy, portable codec or deployment changes.

Verification: 1,282 library tests pass (999 MTG, 249 wire, 34 core), including
five new regressions. Workspace Clippy, architecture and all 49 formatting roots
pass. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-live-battlefield-v1`.


## Shared effect identity construction

`state/entity_effect_mapping.rs` supplies structural mapping on production
`EffectState`, `EffectKind`, `ContinuousEffect`, `AffectedSetPolicy`, and
`LayerPart`. Default type parameters preserve native engine payloads. The same
records can carry caller-bound identities without a parallel bot effect enum.
The outer mapper binds occurrence/game/optional-flow together and delegates
source, timestamp, duration, kind and each typed capture to their shared owners.
Nested mapping covers all six effect families, every affected-set policy,
per-part grouping/ranges, duration conditions, dependencies, read/write tags,
replacement/prevention capacity, delayed source policy, and scheduled arming
and tracked references. It preserves order and duplicates; structural validity
is enforced by the existing local validators, not by silently normalizing data.

These mappers are deliberately not a recipient exporter or an untrusted state
constructor. They evaluate no operation and synthesize no historical resources,
current values or lifetimes. Callers must pre-bound input, establish visibility,
share alias/time bindings, resolve pinned programs and validate the complete
local state through `SemanticSetup`. Local identity reservation follows local
allocator insertion order while retained timestamps/dependencies may have a
different order. Neither order can stand in for the other.

The construction regression installs two mapped base-P/T occurrences around a
damaged creature in a separately initialized engine. Local object/effect identity
history and effect installation order differ; the shared mapper preserves source,
recipient/capture, dependency and timestamp relationships. The creature survives
atomic setup as 5/5, becomes 3/3 when the newer effect is removed, and dies to its
marked damage immediately when the last support is removed through production
commit/state-based processing. Ordinary subsequent priority commands agree and
the original source engine remains unchanged. This is trusted fixture-component
construction, not full-root equivalence or a hidden-information certificate.

Disclosure follow-up: `game/command.rs::boundary_event` defaults effect creation
to Public, but that broad event flag is not a sufficient per-field export policy;
other full mutation payloads also receive it. `EffectState` does not retain an
independent recipient disclosure record. Establish permission for source,
captured values and relationships through the production projection/content
owners before integrating effects into the recipient graph. Do not export a
raw journal or infer that every private capture is visible because a resulting
permanent is public. The full transition-reader/producer audit remains open.

Verification: 1,286 library tests pass (1,003 MTG, 249 wire, 34 core), including
four new mapping/construction regressions. Workspace Clippy, architecture and
all 49 formatting roots pass. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-shared-effects-v1`.
Native schema 14, frozen V8, portable artifacts and deployment are unchanged.


## Continuous effect operand introspection

The [effect-state producer/reader audit](bot-effect-state.md) records the five
examined continuous-effect construction owners, typed reader layouts, and the
remaining disclosure work across the other effect families. The ordinary
characteristic application owner and introspection now share the registered
operation lookup. `visit_captures` covers every current typed reader variant;
`validate_capture_shape` verifies complete operand slices, allowing shared slots
but rejecting missing, mistyped, holed or unexplained payloads. It is generic
over bound object identities and does not inspect hidden engine state.

Tests cover all thirteen variants, optional/shared operands, conflicting aliases,
holes, extreme indexes, callback failure and extra payloads. Existing production
P/T effect-constructor tests also validate their actual operand layouts through
this metadata. These are structural construction guarantees, not disclosure,
semantic scalar validation, full effect projection or admission. Native schema
14 and frozen/portable artifacts remain unchanged.

## Continuous effects in the reference graph

Native reference schema 17 added `continuous_effects`: the active game's
continuous effects, mapped through the shared effect mapper in creation order.
Schema 18 renames the field to `effects` and admits replacement and prevention
effects (see [interception effects](#interception-effects-in-the-reference-graph)).
It follows integration steps 1–3 of the [effect audit](bot-effect-state.md#next-integration).
The disclosure policy is per field:

| Field | Permission owner | Rule |
|---|---|---|
| Identity | Graph allocation | Dense handles in creation-time order; allocation order breaks ties between effects created together. No arena slot. |
| Game and flow | Active scope | Unit fields mean the active game and flow; another flow rejects. A suspended game's effects belong to that game's graph. |
| Source | Reference closure | Card sources are exact visible or retained incarnations. A resolved ability source maps to a retained ability row; a raw ability instance rejects. |
| Controller, program, conditions, layer vocabulary | Public content | Kept as recorded against the pinned pack. |
| Created and part timestamps, turns | History namespaces | Shared with every other graph family. |
| Duration | Shared duration mapper | Foreign scope and event-bound durations reject. |
| Affected set | Reference closure | Dynamic selectors stay selectors; locked recipients must be permitted objects. |
| Operands | Registered operation | Each part's slice must match its operation's shape and every capture must belong to a part. Object operands pass the closure. Scalars fill announced or public slots. |
| Dependencies | Effect handles | A dependency on an effect outside the export rejects. |

Retained ability rows (`ability_snapshots`) reuse the stack-ability reference
export: source, announcement choices, paid cost and activated or triggered payload
identity. Cost and designation sources gain the same variant, so an ability
source no longer rejects there either. An ability row is a source identity only,
never an object that effects apply to.

Evidence: native tests export two ordered pumps whose retained spell source joins
the snapshot closure, and check equality for both recipients and hidden library
twins. A producer fixture covers grouped land type and P/T parts, end-of-combat
flying, a remains-tapped pump and a source-bound control change with its
condition, all from ability or card sources. Rejection tests cover an extra
unexplained capture, a hidden-zone recipient and an unregistered operation.
Across the MTG library suite, every continuous effect present after each command
passed the operand-shape validation, 954 observations spanning nine operations.
Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-continuous-effect-graph-v1`.

This is export only. Reconstructing these rows in atomic setup (step 4) and the
other five effect families remain open. Rust consumers must rebuild; frozen V8,
wire layouts and portable artifacts are unchanged.

## Interception effects in the reference graph

Replacement and prevention readers matched their captures with slice patterns
spread across `game/prevention_matching.rs`, `state/proposal.rs` and the
producers. `state/interception_layout.rs` now owns one layout per produced
predicate and class pair, derived from every constructor:

| Family | Predicate or class | Captures |
|---|---|---|
| Prevention | Locked damage | Recipient (player or object) |
| Prevention | Chosen source; chosen source with life gain | Player, source object |
| Prevention | Chosen unblocked combat source | Player, source object, unprevented amount |
| Prevention | Combat damage | None |
| Prevention | Object combat damage | Object |
| Replacement | Chosen-source reflection; redirection to player | Player, object |
| Replacement | Chosen-source redirection | Player, source object, target object |
| Replacement | Regeneration, destruction removing damage, dies-exile, untap-step restriction | Object |
| Replacement | Outside-game draw | None |
| Replacement | Library-selection draw | Count |

State validation rejects any other shape for a listed pair, so a malformed
shield fails at commit in checked mode instead of silently never matching.
Unlisted pairs keep their existing family checks: generic proposal-index
fixtures use one. The graph exports a replacement or prevention effect only if
its pair has a layout and its captures match. Objects pass the reference
closure; players, amounts and counts are announced or public.

With validation enforced, all 1,365 library tests pass (1,059 MTG, 272 wire,
34 core). Commits in the suites
validated ten of the fifteen listed pairs, all matching. The combat, object
combat, redirection-to-player, dies-exile and damage-removal layouts come
directly from their constructors. A native fixture exports a regeneration shield and a one-damage
prevention shield from activated abilities, equal for both recipients, and a
malformed shield capture rejects. Layout audit logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-interception-layouts-v1`.

## Query, delayed-trigger and scheduled effects

Native schema 19 admits the remaining families, so `effects` now holds the
active game's effects of every family. Query and scheduled layouts are owned
by `game/effect_capture_layout.rs`, next to the game-owned rule tags and
operations:

| Family | Kind and tag or operation | Captures |
|---|---|---|
| Query | Controlled spell resolution authority (permission) | Player |
| Query | Life-paid mana, prevention payment (permissions) | Three integers; recipient and two integers |
| Query | Random block assignment (permission) | None |
| Query | Unlimited block capacity (permission), block each attacker (requirement) | Object |
| Query | Attack if able (requirement) | Player or object |
| Query | Can't block, can't be blocked, can't be regenerated (restrictions) | Object |
| Query | Tag 49 restriction, Island Sanctuary | Player |
| Query | Tag 55 restriction, labeled defender partition | Zero or more object and label pairs |
| Scheduled | Linked-exile return | Primary card's retained information |
| Scheduled | Source-bound phasing | Whether the group phases in tapped |
| Scheduled | Damage history, marked land | None |

Tag 49 was a collision until 12 September 2026: Island Sanctuary's attack
restriction and the labeled defender partition shared `RuleTag(49)` with
different captures, each reader ignoring the other's shape. The partition
now carries tag 55. A checkpoint written before that with a partition
still open under tag 49 loses the partition on restore: the Island
Sanctuary reader ignores its shape and the partition reader looks for 55.
The partition lasts one combat, so only a checkpoint taken during declare
blockers holds one; retained bundles keep their own engines.

Delayed triggers receive every value the scheduling program captured, ordered
by tag, but the tags are not retained. An integer's meaning cannot be
recovered, so only object and player captures are disclosed and anything else
rejects the export. Across the MTG suite, delayed triggers carried no captures
or one object, and no integer capture was withheld. Scheduled
effects carried the phasing flag or the linked-exile primary card.

Evidence: native fixtures export can't-be-regenerated and can't-be-blocked
restrictions from activated abilities, a Coffin's scheduled linked return with
its retained primary card, and a Basilisk's delayed destruction naming the
blocker. Both recipients see the same effects. An unlisted query tag and an
integer delayed-trigger capture each reject. Every query effect present after
each command in the MTG suite matched its layout, covering both tag-49 shapes.
Audit counts are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-effect-families-v1`.

## Effect reconstruction

`reconstruct_effects` maps exported effects of every family to local records
for an independently constructed root (effect audit step 4). The caller supplies
a `SemanticEffectBinder` for objects, sources, timestamps, turns and events.
Local effect identities are allocated from the root's arena in graph order.
Dependencies bind to them, scope becomes the root's active game and flow, and
nothing is evaluated, renewed or replayed from its cause. The caller stages the
records in one transaction, so the production reducer validates the group.

A root must hold every graph timestamp in its original order before any record
refers to it, but a fresh root's timestamp cursor starts near zero. The fixture
therefore reserves one anchor per graph timestamp through
`SemanticSetup::reserve_timestamps`. Each reservation commits an empty checked
transaction and stages no event. It stays test-only until the graph root
constructor uses it.

The native fixture exports the producer board, places each battlefield row in a
fresh, differently seeded root with its graph permanent state mapped through the
same binder, and stages all four effects together. Every row's derived
characteristics match the source: animation, flying, the tapped pump and
control. After both roots pass to the next turn, the expired effects are gone
and the remaining characteristics still match.

## Retained source construction

Reconstructed effects now keep their exact sources. Retained information is
built the way production builds it: an incarnation exists, then a production
zone transition moves it on and captures what it was.

`reconstruct_ability_occurrence` maps a retained activated occurrence to the
stack ability it was, as a local stack object the caller creates next. The
existing announcement constructors bind its choices, locked cost and payment,
and production selects its program and captures. The caller stages the
object and retires it. The retirement's captured information becomes the
effect source, so a re-export names a retained ability row again, not the
source permanent. Triggered occurrences reject because a fresh root has no
retired trigger identity to give them.

`reconstruct_object_placement` maps a live row or a retained card snapshot to
a placement for a local witness card of the same definition and owner. A
permanent keeps its mapped permanent state and counters. A spell gets its bound
choices, cost and payment, and a production-selected program. Cast origin and
method are not graph facts, so it is cast normally from where the witness is.
For a snapshot, the caller then moves the witness on, and production captures
the retained information. Rows with designations or relations reject until
those have constructors. The witness choice belongs to the hypothesis. The
fixture takes a library copy and moves it to its owner's graveyard; the graph
deliberately does not say which current card was the snapshot's successor.

The [graph root constructor](#graph-root-construction) now owns this
staging, and its round-trip tests cover both families. Roots built from the
producer board re-export its three retained ability sources. A second board
pumps a bear with a resolved instant and with the ability of an artifact
sacrificed to pay for it; its roots keep both card snapshots, and the
rebuilt ability names the artifact's snapshot as its source. The sacrifice
cost records no payment source, so only that reference binds a snapshot.
Rejection tests cover witnesses of another card or owner, a card row naming
a source, unbound targets and sources, and an occurrence without an
activated identity.

Validation: library tests pass (1,082 MTG, 272 wire, 34 core), along with
workspace Clippy, architecture and formatting. Still open: triggered
occurrences, designations and relations on witnesses, placing a witness by
hypothesis rather than by library copy, and a graph root constructor that uses
these owners.

## Players in the reference graph

Native reference schema 20 adds `players`: every participant in the active
game, in player order. Each row has participation, starting and current life,
counters, designations, the unlimited-mana flag, the mana pool, turn usage,
failed draw attempts and opening-hand state. These are public facts, and they
share the graph's namespaces. A participation event, and each pooled unit's
production event, take handles in the shared event order. A unit's source
maps through the reference closure, so mana from a departed source names its
snapshot. Turn usage names its turn through the history namespace.
Designations use the same export and support policy as object rows, so a
player's activation markers appear and unsupported stored records reject.
The outside-game pool is exported as a count; its cards are not permitted
graph facts.

A fixture plays a land, casts an artifact and a burn spell at the opponent,
then pools mana from the artifact. For both recipients the rows show the
opponent at 18 of 20 life and the unit naming the artifact's live handle.
The unit's production event is in the event order, and turn usage has one
land and two spells in the current turn. Hidden-library twins give the
opponent identical player rows. Every existing graph fixture exports the
family unchanged.

Validation: library tests pass (1,087 MTG, 274 wire, 34 core), along with
workspace Clippy, architecture and formatting. Teams and the outside-game
pool's permitted identities for its owner remain outside the graph.

## Public zones in the reference graph

Native reference schema 21 adds `zones`. It covers every public region of the
active game other than the battlefield and stack: graveyards, exile and the
command zone. Each row has the region's bound location and all its cards in
region order, so an ordered zone lists its top card last. Cards use the same
object rows as the battlefield: live handles, representation,
characteristics, owner, counters, designations and relations. The rows go
through the same production visibility check.

Completeness is required. A card the recipient cannot fully see, an emblem
without a card representation, or content in any container rejects the whole
graph. Nothing drops silently from a zone. Empty public zones are still
listed, and binding every public region changes the location namespace. A
test that assumed the battlefield was the only bound region now finds the
snapshot's own region instead.

The player fixture now casts two burn spells. For both recipients, the first
player's graveyard lists them in order with the second on top. The other
graveyard and exile are empty, and no hidden zone, battlefield or stack
appears. Hidden-library twins give the opponent identical players and zones.

Validation: library tests pass (1,088 MTG, 274 wire, 34 core), along with
workspace Clippy, architecture and formatting. Face-down cards and emblems in
public zones remain unsupported and reject the graph.

## Graph root construction

`MagicEngine::from_semantic_graph` builds an independent root from one
recipient's reference graph and a `SemanticRootHypothesis`: each library from
the top, each hand, and the public card that is each retained snapshot's
physical successor. The graph deliberately does not link a snapshot to its
successor, so the hypothesis chooses one of the same card and owner. It is
the graph's root constructor, reusing `SemanticSetup`, the production reducer
and the retained-source owners.

Each player's deck is laid out bottom to top: the hypothesis library, then
every card the graph shows that the player owns, then the hand. Every public
row therefore has a known witness card, and the hidden library needs no
reordering. Construction then runs in this order:

1. Reserve timestamp and event anchors in graph order.
2. Bind the graph's locations to the fresh topology.
3. Stage the turn state before any row that names a turn. The current turn
   takes the turn ordinal as its identity; earlier referenced turns keep their
   chronological order below it.
4. Place battlefield rows, then each public zone in order, through
   `reconstruct_object_placement`.
5. Deal the hands.
6. Retain each snapshot. Its successor moves out to the snapshot's state and
   back to its exact place, so the production transition captures the
   retained information; a capture whose characteristics differ from the row
   rejects. Snapshots of a live incarnation, and several captures of one
   incarnation, reject until they have a construction.
7. Announce each retained ability occurrence and retire it.
8. Install every effect in one transaction through `reconstruct_effects`.
9. Stage player state: life, counters, the mana pool with mapped sources and
   events, turn usage, failed draws, opening hand, participation and
   designations.
10. Establish the setup boundary.

Starting life, the active player and an enabled ante zone come from the graph.

Three fixtures cover the constructor. The first plays a land, an artifact
and two burn spells, then pools mana. The second is the producer board of
four continuous effects. The third is the retained board of a resolved
instant and a sacrificed artifact's ability.

For each fixture and recipient, the root is built from the graph with the
true hidden zones and interchangeable successors. It re-exports an identical
graph, and its libraries and hands are the hypothesis's. The same public
commands then drive the source and the root through the end of the next
turn: draws, mana emptying, expiring effects and turn changes. After every
command, both recipients' graphs stay equal.

Rejection tests cover another pack, a hypothesis naming other players, and
successors that are missing, of another card or shared by two snapshots.

Native reference schema 22 adds `priority`: the active flow's window, trigger
placement or unavailable state, with its holder, starting player and passes.
The window's revision is a local decision fence, so it stays out of the graph.
The root stages the window after player state, fenced at its own revision. A
root built after the first player passes keeps the opponent holding priority
with that pass recorded, and it continues like its source.

Native reference schema 23 gives each stack entry its spell's card row, the
same object row as the battlefield, so a root can place the card. Abilities
have no card row; their references carry the source and the activated
identity. The root places the stack bottom first, after retained snapshots
and ability occurrences, so an ability can name a departed source. Spells
come from witness cards and activated abilities are announced from their
references. A board with a pump spell, and a sacrificed artifact's pump
ability, waiting on the stack rebuilds for both recipients. It resolves both
exactly like its source through the next turn.

Retained combat installs last, together with the priority window, through
`SemanticSetup::initialize_combat` as an initial fact; no declaration is
replayed. A combat binder maps attackers, blockers, references and events
through the root's bindings. The combat takes a fresh identity, and bands
keep their graph numbering. Combat-opponent relations on rows derive from
the installed combat, so placement accepts them; stored relations still
reject. A retained capture whose relations differ from the snapshot row
rejects. A root built at the declare-blockers step, with one bear blocking
another, runs damage, deaths and the next turn exactly like its source for
both recipients.

## Sampled hypotheses and hidden rights

`sample_root_hypothesis` draws a root hypothesis from the recipient's graph,
knowledge, current hidden rights and each player's decklist. It uses a
`DeterministicRng` stream separate from any game's RNG. Each player's hidden
cards are their decklist less every card the graph shows them owning, and
must match the knowledge's library and hand counts. Each deal keeps
remembered hand cards in hand, known library positions in place and
remembered library members in the library. The rest are dealt uniformly.
The deal must pass the knowledge component and hold every card the rights
name; up to 64 deals are tried. Snapshot successors take the first unused
public card of the same definition and owner.

Rights are not memory. A graph's handles depend on every card its recipient
currently sees, including library cards shown by a grant. A root must
therefore grant exactly the current rights, never remembered cards.
`MagicEngine::recipient_hidden_rights` reports them per player: library
positions from a grant, library cards known without a position, and another
player's visible hand cards. It uses the same retained visibility as the
knowledge export. The hypothesis carries them, and the root grants them
through the production grant constructor, with positions where granted.

After a real selection, the chooser keeps rights to the three cards it
ordered. Eight seeds each keep those three on top and the chooser's own hand
exact, and give the opponent a hand of the right size. They vary the order
below. Every sample builds a root that re-exports the chooser's graph
unchanged. A decklist that cannot cover the graph's cards rejects.

## Random-game root audit

A seeded audit plays random games with two small real Unlimited decks, red
and green against white and green, through the action layer. The policy
prefers any action except passing or cancelling. At every third decision,
each recipient's graph must either reject with a named reason or rebuild
into a root, from the true hidden zones and rights, that re-exports it
exactly. Rejections are tallied with the families the graph holds.

Its first run found a silent divergence. Mid-payment, a land being tapped
for mana shows as tapped in the view but not in its row, and the rebuilt
root, at a plain priority window, broke a handle tie the other way. Native
reference schema 24 therefore adds `pending`, true while a decision or
paused transaction is in progress. The root rejects it until the decision
context has a construction. On a longer run, 5,876 positions rebuilt
exactly; the rest rejected for pending decisions (268) or for stored
relations from resolved auras (270). The retained unit-test configuration
of four games and 300 decisions rebuilds 798 positions in about 12 seconds.

Native reference schema 25 adds `relations`: the active game's stored
relations, such as attachments, in creation order with their source,
creation time and duration. Rows already show each relation's kind and
endpoints, but a root needs the whole record, and an endpoint the recipient
cannot bind rejects the graph. The root checks that every relation a row
shows derives from combat or has a record. It installs the records after
all rows are placed, so object placement no longer handles relations. A bear
enchanted by a +1/+2 aura rebuilds as a 3/4 with its attachment and continues
like its source. On the longer audit run, 2,090 positions rebuilt exactly and
only pending decisions still rejected.

Triggered abilities on the stack now rebuild as production places them.
The root queues the trigger, which allocates a local trigger identity,
then places it: it leaves the queue and becomes a stack object in one stage.
`reconstruct_triggered_occurrence` binds its source, captures, targets and
optional cost, and production selects its program; no triggering event is
replayed. A creature that gains life when another enters, with that trigger
waiting after a bear enters, rebuilds and resolves like its source for both
recipients.

Tokens have no physical card, so they never take a witness or count toward
a decklist. The root creates each live token as its row describes, with its
token card, owner and creator, permanent state and counters. It inserts the
token at its battlefield index, so the battlefield order and handle ties
match. Token creation comes after card snapshots, since a creator may be
one. A departed token's snapshot has no successor. The root creates a token
in the snapshot's state and retires it, so production captures the retained
information. In the fixture, an artifact makes two 1/1 Wasps and a bear
follows. A pump spell targets a Wasp and a 1-damage spell kills it in
response, so the pump waits on the stack naming the departed token. Roots
built for both recipients keep the surviving Wasp in place and let the pump
fizzle like the source.

Open: pending decisions, which reject; face-down cards and teams; snapshots
whose successor is hidden or still live; a sampled choice among
distinguishable successors; and a decklist prior for an opponent whose list
is unknown.

## Native belief search

`semantic_belief_search` is the first opt-in native search path. It takes one
recipient's graph, knowledge, current hidden rights and each player's
decklist, and samples up to 32 hypotheses from independent seeds. Each
becomes an independent root and a `HypotheticalPosition`, and the existing
`belief_minimax` compares the root actor's actions across them with the
material evaluator. The live engine is never consulted. Every root
re-exports the recipient's graph, so the worlds share its handles and a
chosen action names the same objects in the recipient's own view.

A real game with the audit decks is played to the first player's main phase
on turn 3, a stable decision. The search runs from that recipient's graph, a
fresh knowledge export and its rights over four worlds. It returns an action
for that player which is among the source position's legal actions and
dispatches there.

A root cannot stand at a pending decision, but the search can reach one. The
request carries the recipient's last stable graph and a prefix: the public
actions taken since then. Every world is built at the stable graph and
replays the prefix to the same pending decision before the search starts.
Prefix actions name the recipient's handles, so they must be its own
actions or name no object. `MagicEngine::semantic_dispatch` maps a chosen
action to a command in the live game through that game's own view of the
same facts; only the mapping reads the live game. An answer to a pending
decision resumes the pending command, so it takes that command's identity.

In the test, a first player casts a zero-cost Shock through the native
dispatch, leaving the live game waiting for a target. Searching from the
stable graph taken before the cast, with the cast as the prefix, every
world stands at the target choice and the candidates are its answers. The
chosen answer resumes the live cast.

### Native closed-loop matches

`examples/bot_match_native.rs` plays whole games between two native bots
with the audit's red-green and white-green Unlimited decks. At every stable
decision it captures each recipient's fresh
[checkpoint](recipient-checkpoint-envelopes.md#envelope-codec): graph,
knowledge export and rights. Every decision is searched from the acting
recipient's last stable checkpoint, with the public actions taken since as
the prefix. The chosen
action is dispatched to the live game. It reports decisions, pending
decisions, mean search time, winners, action kinds and the reason any game
stopped.

The first runs exposed two faults. Native roots were not certified for
reversible planning, so cast, target, pay and cancel repeated as progress;
roots are now certified, as materialized roots are. Two searches over
different samples then disagreed: the stable search chose to cast, and the
pending search preferred to cancel back to the stable decision. The search
now remembers each world's planning-cycle keys for the positions the
prefix passed through, and `belief_minimax_after` treats returning to one
as a cycle. Once a bot has chosen an announcement at a stable decision,
where the alternatives were compared, it finishes that announcement. A
fresh pending root without history may still cancel.

With depth 2, 2,000 nodes and four worlds per decision, four games finished
in 1,623 decisions, 131 of them pending decisions reached by replay, with no
failures and a mean search of 263 ms in release. White-green won all four.
This is a closed-loop experiment on one pair of small decks, not a strength
or deadline result.

A position without the frozen V8 export, such as a native root, now has a
native information key. It hashes what its recipient sees: the reference
graph, the hidden cards it has a right to see, and its own hand, which the
graph leaves out. Before this, every such world shared one fallback key. The
graph's wire codec lives in `vizier-magic-wire`, above the engine, so the
key hashes the graph's derived debug form instead. Every type in the graph
iterates in a fixed order, and the key never leaves the process. Roots that differ only in an
opponent's hidden order share a key, and a different card in the
recipient's own hand changes it. Strength, deadlines, portable parity and
full duels remain Phase 5 gates.

### Recipient bot against V8

`examples/recipient_versus_v8.rs` in `vizier-game-core` plays the recipient
bot against the V8 bot on V8's targeted-spells profile. Both use its 40-card
deck of Islands, Forests, Mountains, Grizzly Bears, Ironroot Treefolk,
Prodigal Sorcerer, Lightning Bolt, Counterspell and Measured Flame. Each pair
of shuffled decks is played twice with the seats swapped, from dealt opening
hands. Both bots search at depth 3 with 1,024 nodes, 40,960 rules work and
two worlds.

The recipient bot searches through `RecipientSearchKernel`. Its checkpoint
is exported at every stable decision of the game. The prefix is every action
taken since: its own, and the other bot's actions that name no object, such
as passing. An action of the other bot that names one of its own objects is
in handles the recipient cannot replay. The harness would then take the
recipient's first legal action and count a fallback; none occurred.

Worlds are searched under the prototype action policy, as V8's are, except
that the recipient keeps targets on its own objects. Seven games finished
before the run was stopped: V8 won four, the recipient won two (once in
each seat), and one game reached the 2,500-decision cap at 20 life to 16
in V8's favor. Without the policy, two of three finished games went to V8
and one reached the cap. Each game takes about forty minutes, since both
bots search at every decision, so this harness is a diagnostic rather
than a gate. The [search agent plan](bot-search-agent.md) measures the
search on the puzzle sweep instead.

### Puzzle sweep

`examples/recipient_puzzles.rs` in `vizier-game-core` plays the 24
authored one-turn puzzles with the recipient bot in the human seat,
against a passive opponent or a second searching seat, from
`MagicEngine::new_puzzle` positions. It searches with a turn objective:
player one must win during turn 1, as the puzzle objective receipt counts
it. It reports each puzzle's result and time, and with
`VIZIER_PUZZLE_TRACE` every search's depth, nodes, transitions, rules
work and table hits. `scripts/sweep-recipient-puzzles.sh` runs the
puzzles as parallel processes (`JOBS`, default four) and prints the
solved count, since the hard puzzles each take minutes of search. The
bot solves 20 of 24 against the passive opponent; the
[search agent plan](bot-search-agent.md) records each failure's cause
and the steps that address them. `search_node_bench` in `vizier-magic`
times what one search node costs on a puzzle board, in seconds, and is
the loop for making state visits cheap.
