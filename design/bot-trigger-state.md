# Triggered occurrences in independent engine states

Status: active

Implementation design; complete executable trigger/root import remains incomplete.

10 September 2026. Reader and producer audit at `9f9b1e7a1` for
[generic production state](bot-generic-state.md). Paths below are relative to
`crates/vizier-magic/src/`. This completes the examined trigger slice of the
coverage ledger, not the whole production-state audit.

## Construction decision

A trigger occurrence contains historical inputs to a production program. The
bot must preserve the permitted inputs and run that program in its independent
engine. It does not need a separate trigger evaluator or a reconstruction of
the entire event that originally produced the trigger.

Separate stable decision roots from unfinished boundary work. A queued or
stacked trigger at a stable root can use fresh local occurrence/event identities
with preserved relationships. `caused_by` is range-checked in queued state; it
is not a request to fetch the original journal event during trigger resolution.
In contrast, `command_boundary::validate_work` requires each yielded observation's
cause to exist in that boundary's staged events. That private resumable boundary
is not a public input. Let the ordinary work runner finish it before exporting a
stable root; do not manufacture a matching event journal to import it.

The next implementation seam is a recipient-projected occurrence record with
mapped capture references and explicit completeness. Reuse `PendingTrigger`,
`PendingTriggersChanged`, `trigger_object` and `stack_object::ability` after
local binding. `SemanticSetup` already stages the queue event atomically. There
is no evidence that another queue reducer or trigger simulator is needed.

## Actual capture producers

The table records current construction, not a second dispatch table to implement
in bot code. All these producers build `ObservedTrigger`; the boundary may retain
it before `trigger_materialization::enqueue_in_flow` creates `PendingTrigger`.
Capture order and multiplicity are significant even when two values are equal.

| Production owner | Retained inputs | Permitted-fact obligation |
|---|---|---|
| `triggers_zone::collect_catalog_triggers` | One object reference to the observed zone-change subject, including the spell for a cast trigger. The trigger source can independently be last-known. | Export the permitted historical incarnation; do not bind a hidden successor by physical component identity. The subject and the source are different edges. |
| `triggers_zone::collect_in_flow`, delayed event branch | The delayed effect's capture prefix; its final object capture is used to match the triggering zone event and is removed from the queued payload. | Resolve the effect's capture authorization and preserve the retained prefix. The current source card alone cannot derive it. |
| `triggers_step::collect_boundary_triggers` | Optional active player, followed by each declared turn-start untapped-land count. | The count is historical, before subsequent untap/state changes. It cannot be recalculated from the current battlefield. |
| `triggers_state::collect_state_triggers` | One object reference to the source. | Preserve exact source incarnation. Waiting/stack occurrences suppress duplicate state triggers, so dropping them changes future behavior. |
| `damage_triggers::collect`, source damages player | One recipient player for each qualifying positive damage recipient. | Use the actual recipient after damage processing; preserve separate occurrences. |
| Same owner, source damages any recipient | Source controller and summed positive damage. | Retain the amount actually dealt, not printed damage or current marked damage. |
| Same owner, source receives damage | Empty capture vector for each qualifying recipient assignment. | Empty captures do not mean no occurrence; multiplicity survives. |
| Same owner, source controller receives damage | Summed positive damage to that controller. | Retain the historical total; current life does not identify it. |
| `combat_partition::observe_attackers` and `observe_unblocked_attackers` | Empty captures. | Preserve source, controller and distinct occurrences; do not rerun combat declarations. |
| `delayed_destruction::becomes_blocking_triggers` | Empty captures. | A real blocking trigger remains an occurrence after the blocking event. |
| `delayed_destruction::observe_pair` | One reference to the other combatant. | Preserve each pair and the other combatant's old information after departure. |
| `land_play_triggers::collect` | Source controller as player. | Preserve occurrence controller/player identity even if control later changes. |
| `permanent_tap_triggers::collect` | A player selected by controller scope; for an attached subject and an object parameter, also the tapped object. | Preserve the observed controller and subject, not the current attachment/controller. |
| `mana_activation_triggers::collect_observation` | Matched captured player for each non-mana trigger. | Reuse the production matcher. Triggered mana production has a separate immediate path and must not become a queued trigger. |
| `schedule::plan_boundary` and `collect_boundary_triggers` | Either the whole effect capture vector or its currently live, unphased permanent-object subset, according to registration. | The chosen occurrence payload is historical. Do not rerun the filter later at import. Preserve consumed one-shot versus remaining recurring effects separately. |

`command_boundary::restore_observed_triggers` is checkpoint restoration, not a
new causal producer. `payment_search_damage::trigger_loss` constructs an
uninstalled evaluation payload to estimate damage from a prospective payment;
it must not allocate an imported occurrence. Test-only `ObservedTrigger`
constructors are not public capture contracts. The current game-module census
finds reflexive trigger consumers but no ordinary `ReflexiveTriggered` producer;
reflexive roots remain unsupported until their producing owner is identified.

## Fields and transition readers

| Field or relationship | Existing reader / invariant | Independent construction |
|---|---|---|
| Flow address | Enqueue groups by flow; placement and controlled-player authority use that flow. | Map public topology/authority to fresh local game/flow IDs. Reject unsupported topology. |
| Trigger ID | `event_trigger::replace_pending` allocates contiguous new IDs and forbids reuse; graph validation enforces uniqueness. Stack kind retains the occurrence ID. | Allocate locally and preserve identity across queue-to-stack transition. Never export allocator values or use card definition as occurrence identity. |
| Queue order and `placement` | `trigger_placement` groups ready controllers, requires full permutations, and creates objects in queue order. Reducer permits only retained placement or Waiting→Ready→Ordered for an existing ID. | Preserve queue order, controller grouping and current placement. A raw vector sorted by source/card would change behavior. |
| Ability definition | Target offers, rule text, payment metadata, conditions and program parameters use the pinned definition. | Use stable content identity, independently of current effective ability ordinal. |
| Program | Enqueue retains selected resolution program; stack execution reads it. Pinned-content validation accepts known programs but does not prove selection. | Derive and verify through the production selection owner. Reject unexplained selections; do not accept an arbitrary known program. |
| Source | Conditions, controller/attachment fallback, object parameters and source-sensitive effects read it. | Use permitted exact-incarnation reference closure and full historical state when required. |
| Controller and owner | Pending controller drives placement. `trigger_object` initially sets both stack owner and controller from it. Resolution/player-choice helpers read the retained controller. | Preserve announcement ownership/control independently of the source's current controller. |
| `caused_by` | Queue graph validation bounds it against `next_event`; hashes preserve it. Yielded-boundary validation additionally requires an actual staged cause event. | Stable roots use an explicit local anchor with necessary equality/order preserved. Do not copy the live event number or private event gaps. This does not authorize importing yielded boundary records. |
| Captures | `triggers_evaluation::triggered_parameters` consumes ordered per-type player/object/integer streams; linked targets use the first object. `trigger_reference::resolution_trigger_player` also reads captured players/objects. | Preserve values, order, duplicates and reference sharing. A reference-only graph is insufficient for player/integer captures. |
| Target choices and resolution choices | Trigger placement obtains real target groups. Evaluation also uses targets, numeric resolution choices and ordered object selections. | Reuse existing choice construction, then production continuation. Do not confuse captured information with target legality or resolution-time choices. |
| Source/capture departure | `trigger_reference::update_observed`, `state/transition_apply` and `StackAbilityState::try_map_information_references` retain old-object information as last-known. | Map the same incarnation. No successor chasing, historical payment replay or target resurrection. |

`triggered_parameters` has production fallbacks: absent captured players use the
ability controller, and absent captured objects use the source. These describe
valid producer payloads; they are not permission for an importer to omit unknown
captures. Integer streams can also come from resolution payment choices when
the definition requests a resolution number choice. Preserve that distinction.

The schedule code retains a resolution-override seam, but all seven current
registrations use `DelayedResolution::Catalog`. Do not invent a currently used
alternate scheduled-program class from that seam. The existing
`yielded_triggers_retain_the_selected_resolution_program` test deliberately
injects an override to test private checkpoint retention; it is not evidence
that recipient-safe construction of an arbitrary override is supported.

## Projection and implementation sequence

Current `project_trigger_order` exposes recipient-only candidate positions,
source presentation, ability identity and rules text. It does not expose capture
values, stable occurrence identity, historical controller facts or causal anchors.
Native reference schema 4 had no triggered-announcement component. Schema 5 adds
ordinary captures below; neither version is a complete trigger root.

1. Add occurrence bindings to the recipient semantic graph. Preserve distinct
   identical-looking triggers; keep displayed order choices associated with the
   same occurrences after local rebinding. Do not use private trigger IDs or UI
   candidate positions as cross-world information-set keys.
2. Establish capture visibility at the production projection owner. Object
   captures need scoped historical-reference authorization; player/integer
   captures need their production observation/content basis. Delayed effect
   captures need their own permitted construction basis. Unknown fields reject
   the capability or require a constrained hypothesis; they do not become empty.
   Prefer shared typed producer metadata over matching card names or opcodes.
3. Export one bounded semantic occurrence payload, including capture completeness,
   and map it to the existing local pending/stack types. Preserve necessary
   causal equality/order through local anchors without requiring the original
   journal. Share program/capture interpretation with production rather than
   re-observing the historical action on the current state.
4. Stage the whole queue, referenced snapshots/effects and stack with the other
   public and sampled state before running the normal boundary. A not-yet-chosen
   order must reach the real order decision, not an arbitrary chosen order.
5. Bind complete bounded permutations to production order commands. Couple those
   decisions across belief worlds only after the generic information-set
   identity requirement is met. Ordinary legal-choice enumeration alone does
   not establish coupling.

Required evidence: two identical source/ability occurrences with different
captures; actual damage/prevention totals versus equal current life; turn-start
counts versus current untapped lands; departed combat/zone subjects; one-shot
and recurring delayed captures; source-control changes; partially ordered queues;
private-history/allocation twins; rejected missing captures and forged program
selection; unchanged future observations, decisions and transitions after fresh
construction. These are future acceptance tests, not results of this audit.

The full importer, effect/knowledge closure, sampled inventory conservation,
complete deck matches, portable parity, performance and optional browser
integration remain requirements of the parent design.

## Local ordering implementation

`game/decision_trigger_order.rs` now enumerates full bottom-to-top permutations
for both the production request and its recipient view. It uses the existing
`decision_indices` enumerator, with the 64-position and 1,024-choice limits.
It validates bounds before collecting candidates, rejects zero/duplicate IDs
and preserves distinct options even when their presentations are identical.
Prefixes follow declared candidate order; a truncated prefix is incomplete.

`MagicView::bounded_choice_commands` binds these orders to the current local
fence after authority/conflicting-request checks. Trigger ordering has no
cancel or automatic-pass option. View option positions are not persistent
semantic occurrence bindings. The native session adapter described below supplies
those bindings; queue/capture import and cross-world coupling remain open.

Tests compare complete small domains with the production request validator,
check prefixes and maximal structural inputs without factorial expansion, and
execute both real Tetravus upkeep orders on separate production-engine forks.
The real continuation checks bottom-to-top stack occurrence identity and parent
preservation. Its existing fixture enables unlimited mana to reach upkeep; this
is a choice/continuation regression, not unchanged-deck or strength acceptance.

Verification: all 1,226 MTG/wire/game-core library tests pass, alongside workspace
Clippy, the card-scale architecture check and all 49 Rust formatting roots. The
focused trigger-order suite passes 11 tests. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-trigger-order-enumeration-v1`.
The final cleanup changes only a checked integer conversion in a test and the
audit document's status label. No portable codec, deployed bot or default choice
policy changes; root reconstruction and performance acceptance remain open.

## Native occurrence binding implementation

`analysis/semantic_triggers.rs` adds recipient-local occurrence handles to
`SemanticPosition`. Initial allocation follows permitted ordering candidates,
then visible stack entries; raw trigger counters and gaps stay internal. Refresh
retains a handle when the same occurrence moves onto the stack. Already observed
occurrences can also remain queued while an earlier trigger needs targets; those
bindings are retained without exposing the queue or allocating unseen entries.
Disappeared occurrences retire, and the monotonically increasing handle counter
prevents reuse. Each recipient refreshes on every completed transition.

`trigger_occurrences(viewer)` exposes current order candidates and stack-object
associations only. It has no capture payload, historical source data or private
trigger IDs. `SemanticDecisionKind::TriggerOrder` uses these handles and binds
through the current production ordering request, requiring the complete distinct
permutation and current authority. The snapshot-only answer adapter explicitly
rejects this variant; persistent bindings belong to `SemanticPosition`.

Regressions reach real Tetravus upkeep ordering, execute both orders and continue
through normal resolution choices until the stack clears. They verify retained
queue-to-stack handles, recipient isolation, parent preservation, forged/wrong
stage/wrong player rejection and equal answers across private allocator gaps.
Separate lifecycle fixtures check nonreuse after retirement and known queued
bindings during an omitted-order-view interval; those are binding tests, not
fresh public-root reconstruction. Occurrence counts are bounded independently
of the private numeric values. Full capture projection/import, hypothetical
memory constraints, cross-world information keys and search remain required.

Verification: all 1,230 combined MTG/wire/game-core library tests pass, with
workspace Clippy, card-scale architecture and 49 Rust formatting checks. The
final cleanup adds a statement terminator and combines a test conditional;
focused trigger-identity tests run again afterward. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-semantic-trigger-identities-v1`.
Rust consumers must rebuild for the added native answer variant; no stored or
portable schema changes. The frozen V8 adapter, deployed bot and default policy
remain unchanged. Added per-recipient binding work still needs portable memory
and deadline measurement with the complete generic implementation.

## Ordinary trigger capture component

Native reference schema 5 adds `SemanticTriggeredAnnouncement` to stack and
historical object reference records. The payload contains the pinned ability,
owner/controller and an ordered vector of semantic object references, player IDs
and integers. It exports no raw capture registers, program ID, private trigger
ID or event number. Each object capture passes through the same scoped reference
closure as sources and selected targets, preserving historical snapshots and
shared references without following a hidden successor.

`game/trigger_capture_schema.rs` owns the ordinary observation input contract.
It checks declared event/subject metadata and typed program parameters, never
card names or instruction sequences. Step observations require an explicit
captured player and each declared nonnegative turn-start land count. Damage
amounts must be positive. Other supported ordinary event families require their
producer's object/player or empty payload shape. This is a projection/construction
contract; the existing collectors still decide whether a trigger occurs and
calculate its historical inputs. It is not a new trigger evaluator or proof of
the entire originating event history.

Linked ability histories reject until effect capture authorization is available;
reflexive announcements reject in this component. A boundary with no active
player cannot use an absent player as an unspecified value. Unsupported value
kinds, unexplained extra inputs and inconsistent programs reject. Shared live
queue and yielded-observation program selection now also supplies reconstruction.

`LocalTriggeredAnnouncement` supplies already-mapped source, choices, cost,
payment, instance, trigger and event facts. Reconstruction validates content,
player bindings, allocated occurrence/event ranges and the capture contract,
resumes exact information references and preserves selected targets. It neither
replays the triggering event nor spends/refunds resources. The caller still owns
queue/stack installation and full state/content validation; this is a component
constructor, not generic public-root admission.

Regression tests rebuild owned production stack payloads for real Tetravus upkeep
captures and Soul Warden after Lightning Bolt kills its captured creature. The
latter retains a last-known subject and resolves the life gain normally; a
private subject snapshot rejects. Metadata tests cover ordinary event-family
shapes and historical counts separately from real game execution. The existing
fixtures enable unlimited mana to isolate continuation, so these tests are not
unchanged-deck or playing-strength evidence.

Native Rust consumers rebuild for schema 5; there is no stored migration or
portable codec change. Full historical snapshot/effect/knowledge construction,
linked captures, queue/root import, cross-world information keys, portable parity,
deadline reliability and optional browser/search integration remain open.

Verification for schema 5: all 1,235 MTG/wire/game-core library tests pass, along
with workspace Clippy, card-scale architecture and all 49 Rust formatting roots.
After the style-only match cleanup, 46 focused trigger tests pass. Evidence is
retained at `/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-trigger-captures-v1`.
These checks cover native components and ordinary production continuations;
no new portable parity, full-deck, latency or playing-strength result is claimed.

## Pending construction through fresh initialization

`SemanticTriggeredAnnouncement::reconstruct_pending` now returns the production
`PendingTrigger` from permitted capture facts and explicit `LocalPendingTrigger`
bindings. It shares capture/program validation with stack reconstruction. Pending
records have one controller rather than separate stack ownership/control, so a
payload with different owner and controller rejects. Placement and cause anchors
are explicit. A proposed trigger ID must not be retired; its actual allocation
is still checked by the existing queue reducer when the whole batch is staged.

The constructor validates with a transient payload; it does not install a stack
object or allocate an ability instance. `SemanticSetup` stages
`PendingTriggersChanged`, and its normal finishing boundary performs queue
placement through the existing production factory. No new queue allocator,
placement simulator, historical resource refund or causal-event replay was needed.
An already-stacked occurrence with selected targets/choices must still use stack
reconstruction, not a pending queue that would ask for those choices again.

The fresh-engine regression starts from explicit fixture inventories, stages
preexisting Soul Warden and Grizzly Bears through the normal zone reducer, binds
their visible semantic identities to fresh local objects, and stages one pending
life-gain trigger. Boundary processing creates exactly one ability and allocates
its real instance; resolution grants the same life as the original continuation.
The physical component count is preserved. The test does not clone the original
engine into construction or replay either creature cast/entry to obtain the
trigger. It checks fresh object correspondence, parent preservation and state/
content validation. A missing predecessor in a proposed ID batch fails the real
reducer, rolls back the queue/cursor and poisons initialization.

This establishes a capture-to-initialization path for a no-target fixture, not a
complete generic root importer. Other public timing/history, full historical
snapshots, hidden-memory constraints, all inventories and linked effects still
need their full graph construction. No native reference schema change, portable
codec change or new full-deck/performance/strength result is implied.

Pending-construction verification: three focused tests and all 1,238 required
library tests pass, together with workspace Clippy, card-scale architecture and
49-root formatting checks. Evidence is retained locally in
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-pending-trigger-setup-v1`.
