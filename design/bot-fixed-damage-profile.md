# Independent simulation of fixed tap damage

Status: active

This is the active V7 successor to the validated V6 simulation milestone in
[the minimax record](bot-minimax.md). Native present-source execution, wire
codecs, target actions, departed-card reconstruction and blocker replay are
implemented. Native, portable and first mixed-deck full-duel gates pass.
It continues the broader
[simulation engine plan](bot-simulation-engine-plan.md); it does not establish
support for the full Revised pool or general effect continuations.

The first useful increment is a declared inventory containing the existing
admitted basic lands and printed creatures, plus creatures with a fixed
tap-to-deal-one-damage ability such as Prodigal Sorcerer. The independent engine
must execute the production activation, target validation, damage, state-based
actions, and stack resolution. It must not copy a live continuation or rebuild
those rules in the bot.

## Profile and admission

`SimulationProfileId::DeclaredTapDamageV1` is a separate versioned profile.
The existing whole-pack analysis and declared printed-combat profiles retain
their narrower admission. Observation schema 7 and Simulation ABI 5 identify
the additional facts below; Game ABI 10 remains unchanged. The declared-prior
envelope requires the selected profile. Old simulation modules fail capability
negotiation before receiving new facts; retained Game hosts keep their ordinary
game interface.

The immutable, publicly declared inventory closure is the admission boundary.
It includes the pinned core rules, reachable mechanic descriptors and their
capabilities. Admission must not vary with the actual hidden hand, hidden deck
order, private modifier storage, or a hidden source relationship.

The additional activated ability is deliberately narrow:

- A constant-stat printed creature has an ordinary battlefield activation under
  its controller's authority. Existing typed readiness and timing rules apply.
- The cost is tapping that source. There is no mana cost, source-disposition or
  counter cost, additional cost, mode, alternative payment, or tracked condition.
- Exactly one target is required: a player or an eligible visible creature,
  selected by the activating player through the production target request.
- The effect proposes exactly one point of damage to that target. It has no
  rider, replacement, prevention, trigger, copy, attachment, ownership change,
  resolution choice, or variable amount.
- Other characteristics and printed Flying/Reach support remain subject to the
  existing profile's typed checks. The increment does not add trample, banding,
  regeneration, protection, damage prevention, or activated mana changes.

The compiler's `multi_targeted_damage` lowering is a candidate canonical shape:
one typed target parameter, target validation, a constant-one operand, a damage
proposal and return. Implementation must verify the actual compiled Prodigal
definition and every relevant operand/capability. A superficially similar list
of opcodes is insufficient. Equivalent renamed definitions should pass; names,
Oracle text, and rendered ability text must never dispatch runtime semantics.

## Production owners and current gaps

Paths below are under `crates/vizier-magic/src/` unless otherwise stated.

| Owner | Existing responsibility and integration requirement |
| --- | --- |
| `game/activation.rs` | Validates activation, opens target selection before paying the tap cost, locks costs, and creates the activated stack object. Replay this owner. |
| `game/resolve.rs` | `choose_targets` validates the original transaction and target decision. Live dispatch must preserve its command ID and base revision. |
| `game/triggers.rs` | Resolves stack abilities through the shared effect evaluator and the ordinary resolution boundary. |
| `game/triggers_targets.rs`, `game/query_ability_targets.rs` | Revalidate chosen targets and detect an ability whose selected targets are all illegal. |
| `state/transition_apply.rs` | Canonical zone changes remap source/information references to newly created last-known information. |
| `state/entity.rs` | `StackAbilityState::try_map_information_references` deliberately does not retarget chosen targets when an incarnation leaves play. |
| `game/projection_stack.rs`, `game/projection.rs` | Project permitted source facts, including visible last-known source definitions. Current display projection omits departed object targets and does not expose a numeric ability ordinal or a source-to-current-physical-card relation. |
| `game/types.rs` | Owns typed visible target requests, target groups, stack objects and target choices. Reuse these semantic owners where their scope matches. |
| `game/analysis/profile.rs`, `rules_profile.rs`, `simulation_inventory.rs` | Own immutable profile and declared-inventory admission. Add a separate closure here. |
| `game/projection_simulation.rs`, `projection_simulation_knowledge.rs` | Own recipient-scoped semantic projection. Ability and past-reference helpers add the fixed-damage facts without exposing another player's cursor. |
| `game/analysis/simulation_stack_root.rs`, `materialize.rs` | Reconstruct spells through production cast/payment; the ability/past helpers preserve mixed stack order and bounded past incarnations. |
| `game/analysis/simulation_actions.rs`, `simulation_root.rs` | Generate independent semantic actions, validate root membership and translate only a fenced live root. Add activation/target choices with original-transaction resume. |
| `game/analysis/simulation_planning.rs`, `simulation_completion.rs` | Certify reversible planning costs and bounded horizon completion. Ability announcement before tap-cost commitment is distinct from committed activation/resolution. |
| `game/projection_simulation_combat.rs`, `game/analysis/simulation_combat_root.rs`, `simulation_position.rs` | Reconstruct combat and validate damage/timing. Add persistent blocked status, departed combat relationships and marked damage outside combat. |
| `game/analysis/simulation_hash.rs` | Hash canonical typed permitted facts and hypothetical routing capabilities. Include the new relationships without authoritative IDs. |

The wire owner remains `vizier-magic-wire`, with a new versioned observation in
`proto/vizier/analysis/`. GameCore, the dedicated simulation artifact and the trusted
live-root bridge must negotiate the same capability. No tactical preview is
added to the normal authoritative rendering protocol for the bot's benefit.

## Semantic facts

The native shape is encoded in `proto/vizier/analysis/v7/simulation.proto`.
Stack entries and past-permanent rows each have a 256-entry bound. Live target
candidates are bounded by 256 permanents plus two players. Past witnesses reuse
the existing physical inventory; counters have an aggregate bound across both
current and past facts. The one-MiB envelope bound still applies.

```rust
struct SimulationStackEntry {
    handle: AnalysisHandle,
    controller: PlayerId,
    kind: SimulationStackKind,
}

enum SimulationStackKind {
    CreatureSpell { card: AnalysisHandle },
    FixedTapDamage {
        source: SimulationSourceRef,
        ability_ordinal: u32,
        target: SimulationStackTarget,
    },
}

enum SimulationSourceRef {
    Present(AnalysisHandle),
    Departed(SimulationPastHandle),
}

enum SimulationStackTarget {
    Player(PlayerId),
    PresentCard(AnalysisHandle),
    DepartedCard(SimulationPastHandle),
}

struct SimulationPastPermanent {
    handle: SimulationPastHandle,
    facts: AnalysisPermanentFacts,
    controlled_since_turn_start: bool,
}

struct SimulationActivationTargetChoice {
    player: PlayerId,
    source: AnalysisHandle,
    ability_ordinal: u32,
    candidates: Vec<SimulationTarget>,
}
```

`SimulationPastHandle` is a new snapshot-local identity domain. It is not an engine object
ID, component ID, last-known-information index, lineage, timestamp, or event ID.
Canonicalization uses permitted facts and explicit public relationship roles.
It must preserve equality of shared references without leaking allocation or
private history through ordering. It has the same one-observation lifetime as
the current analysis handles.

Stack order is semantic, from bottom to top. A physical spell card appears once
in the declared inventory and has a stack entry. An activated ability has a
stack entry but adds no physical card. Define the shared Stack zone's card count
as physical spell cards; `timing.stack_count` counts all stack objects. This
distinction requires a new contract, not a silent reinterpretation of V6.

For this profile the numeric ability ordinal is validated against the pinned
typed definition. Do not export compiled program IDs, captures, locked costs,
internal source references, or a serialized `StackAbilityState` as a substitute
for semantic facts.

A departed target remains a selected target. Removing it from the target list
would change production fizzle behavior: an empty list is not equivalent to
having selected an object that is now illegal. A departed source and departed
target may refer to the same past incarnation and must retain that relationship.

Own pending target selection is exported only when the recipient's ordinary
projection establishes that they own the decision. The profile has one required
target and no target-order permutation. Candidates must come from the shared
production request; no private decision ID crosses the boundary. An opponent's
unseen target cursor must not change admission or expose candidate identities.

## Physical conservation and last-known information

Public source facts are not automatically public knowledge of which current
physical card descended from that source. The current display projection does
not provide that relationship. Do not infer it as a fact by matching names,
definitions, current zone order, or hidden component IDs.

The first departed-source scope should be public battlefield-to-graveyard
transitions with fully known identity. A hypothesis supplies an explicit
`SimulationPastCard { past: SimulationPastHandle, current_card: AnalysisHandle }` witness
binding that past incarnation to an existing physical card in its current known
zone. The witness must match public ownership and identity, satisfy exact
inventory conservation, and create no extra creature or source card. Ambiguous
identical copies require separate hypothetical bindings unless the public
observation itself establishes their continuity.

The first implementation excludes hidden departures, face-down last-known
identity, copies, tokens, merged components, return-to-battlefield histories and
multiple historical incarnations of the same component. Private last-known
records must not affect rejection reasons. If a permitted observation cannot
justify the bounded witness, return an explicit unsupported semantic result.

Only allowlisted last-known facts may be exported. `AnalysisPermanentFacts` is
a reuse of typed facts, not permission to serialize an entire LKI
record. Validate its sufficiency against the reachable production consumers.
No admission decision may consult a hidden record to decide that it is harmless.

## Independent reconstruction

For a present source, create the independent physical inventory and permitted
ordinary timing/combat root using the existing constructor. Reconstruct the
pre-activation source state, then run `ActivateAbility` and `ChooseTargets` to
pay the tap cost and create the stack entry. Rebuild mixed stacks bottom to top.
Preserve ordered mana, public counters, control readiness and all current
relationships. Never install a fabricated stack object or copy live captures.

For an own target-selection root, stop production replay at the independent
target request and require exact recipient projection equality. Keep the new
independent continuation locally. A corresponding live target action uses the
trusted root's original transaction metadata and existing stale/root fences.
Cancellation and low-work yields must preserve the same ownership and
continuation guarantees already tested for payment and mulligan roots.

A departed incarnation needs a validated semantic setup seam owned by the same
zone-change/reducer machinery. Bootstrap the hypothesized earlier permanent,
announce the ability/target through production, and retire that incarnation
through canonical setup so the engine creates its own LKI and new graveyard
object. Source information references then follow LKI while chosen targets keep
the old incarnation. This is construction of a permitted hypothetical root; it
must not invent a public journal or claim a particular unobserved killing spell.

The seam must prove its bounded reachable semantics before general use. For
example, placing lethal marked damage on a live one-toughness source before
announcing its ability would incorrectly kill it too early. A first positive
fixture can instead replay a real two-pinger sequence: announce one ability,
respond by pinging its source, resolve the response, then import the remaining
ability. A general departed-source constructor remains unavailable until it
can preserve the same public state and production resolution semantics without
inventing forbidden history.

Every imported root requires complete recipient re-export equality, valid
sampled actor knowledge, conservation and production next-transition parity.
Use hypothetical witness data only for unknown relations. Root observation
equality alone is not proof that a fabricated history is reachable.

## Combat, marked damage and timing closure

`state::AttackerAssignment` separately owns `block_status`, current blockers and
`blockers_seen`. V6 carried attacker/defender and surviving blocker pairs, which
is insufficient once a ping can kill a blocker before combat damage.

Add normalized typed `SimulationBlockStatus::{Unblocked, Blocked}` to the
public simulation attacker. The production status carries an authoritative
event sequence, which must never cross this boundary. An attacker
whose last blocker died remains blocked and deals no damage to the defending
player in this no-trample profile. Reconstruct that status through the production
declaration/zone-change owners or a validated semantic setup that shares them.
Audit `blockers_seen` and preserve any reachable consumer's needed relationship;
do not assume that an empty current blocker list means unblocked.

A tapped creature remains a declared blocker. Block-then-ping reconstruction
must declare it while eligible, then pay its activation cost, preserving the
block relation. A removed attacker must leave combat through the production
owner. Mixed stack and combat replay must respect this ordering.

The existing profile permits marked damage only in selected postcombat or
completed-damage positions. A ping can mark damage at upkeep, main-phase
priority and combat priority. The new profile must retain that damage throughout
the turn and clear it only through the ordinary cleanup transition. Admission
cannot reuse the old no-damage-at-precombat assumption.

The target scope is ordinary two-player phases already admitted by V6, including
opening and cleanup under their existing contracts, plus ordinary activation
priority windows and recipient-owned target choices. It excludes activating
during an unresolved mandatory combat allocation and other windows where the
production engine does not offer that action. Profile closure needs response
chains and mixed stacks; a temporary one-ability-stack limit is an explicit
incremental gate, not completed support for this card pool.

Set bounded stack, past-reference and witness counts before publishing the
codec. Reuse existing total card/permanent and one-MiB observation limits where
appropriate; verify aggregate bounds rather than only each list. Failure to
fit a bound produces an explicit incomplete/unsupported result.

Committed activation, damage allocation and resolution retain semantic horizon
cost one. Only an engine-certified reversible announcement stage may have zero
cost. Extend stack/combat horizon completion through actual damage and
state-based actions; optional legal choices still branch and spend work.

## Acceptance evidence

Implementation should proceed through focused native gates before portable and
full-duel validation:

1. Compile a pinned real Prodigal fixture. Admit it and an equivalent renamed
   definition; reject altered damage operands, extra effects, costs, tracking,
   target rules and reachable unsupported mechanics. Keep old profile behavior.
2. Compare live and independent activation readiness, target authority,
   cancellation, invalid/stale choices, original transaction resume and bounded
   yields. Import freshly before activation, during own target choice and after
   announcement. No private continuation is an input.
3. Resolve present-source and removed-source abilities through production.
   Preserve nonlethal damage, kill damaged creatures and apply lethal face
   damage. Test a departed target fizzling and a same-definition replacement
   incarnation remaining a different target.
4. Prove physical conservation with source/target shared past references,
   ambiguous identical graveyard cards and invalid/missing/duplicate witnesses.
   Reject multiple pending activations from one physical source: the closed
   tap-only pool has no way to untap it while the stack remains pending. Ability
   entries never add inventory.
5. Exercise block-then-ping, loss of the last blocker while remaining blocked,
   removal of an attacker, and cleanup of precombat marked damage. Compare
   complete damage and subsequent priority, not just intermediate projections.
6. Compare complete native and wire observations across hidden twins with
   different allocation/LKI indices, private RNG, hidden hands and irrelevant
   private history. Include reason codes, candidate ordering, past handles and
   unknown continuity. Test recipient-only target requests and unavailable
   private or face-down source identity.
7. Run GameCore/trusted-root dispatch and dedicated-WASM import/search/commit
   parity. Then run fresh-root-every-decision duels with the declared pool and
   explicit work limits. Keep unsupported roots and unscored searches visible.

## Verified V7 checkpoint

The thirteen native ability regressions pass, including a mixed spell/ability
stack, hidden twins, source removal, target removal, block-then-ping and loss of
the last blocker, private-history twins, invalid witnesses and stale choices.
Two sampler tests cover ambiguous physical continuity and invalid witnesses.
The combined gate passes 1,072 library tests: 794 engine, 245 wire and 33
GameCore. Workspace Clippy also passes after routine explicit-match and
semicolon fixes; no lint exceptions were added.

Five portable fixtures now reach their positions through real land drops,
casts, target choices and response resolution: `ability-ready`, `ability-target`,
`ability-stack`, `ability-source-removed` and `ability-target-removed`. Native
generation, trusted dispatch and TypeScript request-byte parity pass, as do
their dedicated-WASM and full-host comparisons. The ready/target
fixtures complete search depth one under their limits; the other three complete
depth two. Nine retained scenarios also pass native generation and TypeScript
request parity under V7, including ordered mixed-color payment and opening
decisions. All fourteen scenarios match the dedicated WASM and full host,
including complete post-dispatch state bytes and the explicit mixed-color
payment commit. These are transport and semantic checks, not tactical-strength
claims.

Worker reuse, replacement, cancellation, deadlines and recovery pass for the
declared, pending-target and removed-source fixtures. The trusted session also
passes immutable-prior, intervening-live-change and recovery checks on those
three scenarios. Retained V3/V4/V5/V6 modules reject current simulation facts;
their Game ABI 10 hosts still initialize. V2 analysis and ordinary Game ABI
checks pass. Strict TypeScript, formatting, dependency, architecture and package
source checks pass. No push, merge or deployment accompanies this checkpoint.

The dedicated artifact is 6,514,645 bytes raw and 1,869,041 bytes gzip (level 9),
with the same 128-MiB memory limit and no authoritative exports. Its SHA-256 is
`30061a5969a02a4fc37b0c224ea1f47d11ec6d79047524574863f6abf6556274`.
The full host is 11,097,989 bytes raw and 2,733,398 bytes gzip (level 9), SHA-256
`fbd81a6136656c27661fc3318f44c21c16e7d335f8d0dc042231cf57278c9cf8`.
Retained copies are `/tmp/vizier-simulation-v7.wasm` and
`/tmp/vizier-simulation-v7-host.wasm`. Detailed gates are in
`/tmp/vizier-v7-combined-native.log`, `/tmp/vizier-v7-clippy.log`,
`/tmp/vizier-v7-portable-matrix.log`, `/tmp/vizier-v7-worker.log` and
`/tmp/vizier-v7-portable-retained.log`.

`bot_match` accepts a fourth argument, `printed` (the retained default) or
`tap-damage`. The latter uses declared Islands, Forests, Grizzly Bears, Prodigal
Sorcerer and Ironroot Treefolk, with seven-card opening choices and a fresh
observation/hypothesis import at every decision.

The first optimized mixed-deck run completed at decision 1,265 with a Player 1
life-total win. It executed 26 casts, 24 activations/target choices, three
nonempty attacks and 47 blocking decisions. No live-root, hypothetical-import,
dispatch or repeated-root failure occurred. The run used depth three, two
worlds, and the existing 512-node/20,000-work limits per world; 260 searches
were interrupted and 19 finished without a scored horizon. Thus it demonstrates
closed-loop execution, not strong or consistently fast play.

The run consumed 220,298 nodes, 2,113,432 rules work units, 35,180 planning steps
and 16,366 planning-cycle exclusions. Import p50/p95/max was
8.298/21.264/68.694 ms; search was 34.006/2,083.527/7,133.880 ms. Compilation ran
concurrently, so these are diagnostic timings, not reference performance claims.
The retained executable `/tmp/vizier-bot-match-v7-first` has SHA-256
`40627257515eae841709f524896a69ae48ba7ca85193073d152a0f4f7429904b`;
the full trace is `/tmp/vizier-bot-match-v7-first.log`. Browser latency, more
diverse scenarios and broader card semantics remain open.

## Efficiency note: combat damage source order

`game/combat_resolution.rs::remaining_combat_damage_sources` filters unassigned
sources by the acting player's authority. General production combat does not
establish a universal single chooser: banding or other authority changes can
leave choices belonging to different players. Do not generalize a policy's
preferred source order into a rules constraint.

In the currently admitted printed-combat profile there is no banding, trample
or authority redirection and each blocker blocks one attacker. Ambiguous damage
sources are therefore attackers with multiple blockers, under the active
player's authority. A partial source assignment leaves that player responsible
for its other remaining sources. `assign_combat_damage` accepts a nonempty
subset, commits the allocation change, and applies the simultaneous damage
batch only once all required choices are complete.

An explicit minimax policy can retain all generated distributions for the first
remaining source and defer choices beginning with another source. A bounded
generator prefix remains incomplete. Mark that action list
incomplete whenever choices are omitted. The full native legal-action API stays
unchanged, filtered singleton lists never become forced engine continuations,
and combat horizon completion continues until the real batch and state-based
actions finish. This removes source-order permutations from the prototype
policy without a new native batched-action generator. Revisit the authority
proof whenever the admitted profile expands.
