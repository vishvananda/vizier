# Hypothetical player memory and the next effects profile

Status: active

This is the next implementation slice after the V5 milestone in
[the minimax record](bot-minimax.md). It continues the
[simulation engine plan](bot-simulation-engine-plan.md); it does not describe
an implemented general hidden-state engine or a shipping bot policy.

V5 preserves the observing player's admitted permanent object knowledge and
sparse library positions. Its independent worlds do not yet reconstruct an
opponent's private memory of historical bottom choices. Equality with the root
recipient's observation therefore does not establish equality with every
player's actual knowledge. Determinized minimax also retains the distinct
strategy-fusion limitation described in the minimax record.

## One owner for public opening facts

The next schema should retain `state::OpeningHandState` on each
`SimulationPlayer`, including after `Kept`. That existing type owns starting
hand size, free mulligans, mulligans taken and opening status. These are public
round facts; no chosen card identities or private grant records belong here.

Remove the duplicate player/status list from `SimulationOpening`. Replace the
current observation-level opening envelope with
`opening_bottom: Option<SimulationOpeningBottom>` for the recipient's pending
ordered choice. Derive whether opening decisions remain from the canonical
player states and ordinary opening timing. The same helper should serve export,
validation and independent initialization.

Add a typed observation-level `SimulationMemoryBasis`:

- `StandardMulliganOnly`: the admitted rules and public inventory allow the
  ordinary mulligan/deal/draw lifecycle and no other hidden-zone knowledge or
  library mutation mechanics.
- `Unsupported`: this importer cannot reconstruct all actors' remembered facts.

The basis is an interpretation requiring successful validation, not a capability
advertisement by itself. Pin it to the new execution profile and include it,
with the retained public opening facts, in information keys and trusted root
fences. Keep V5 Protobuf frozen and negotiate the next schema/ABI explicitly.
No changes are required to V1 observations or V2 pairwise combat queries.

## Bounded memory derivation

The current basic-land and printed-creature closure has no post-opening shuffle,
reorder, tutor, card return to library, hidden reveal or control-derived access.
Its ordinary later library exits draw from the top. Opening ante occurs before
the final mulligan bottom selection. These exclusions are established from the
immutable rules and explicit public inventory, never by scanning actual hidden
cards, grants or effects.

Within that closure, the last completed bottom selection has
`OpeningHandState::bottom_count()` cards. The possible remaining remembered
cards are the deepest `min(bottom_count, current_library_count)` positions.
Drawing eventually removes those cards from the top of the remaining bottom
group; it does not make another unknown card remembered.

Use the following status distinction:

| Public status | Remembered group from the current completed round |
|---|---|
| `Deciding`, `Kept`, `MulliganDeclared` | The completed bottom group, bounded by remaining library count |
| `Bottoming` | None from the newly shuffled/redrawn round; the new choice is not committed yet |

Declaring another mulligan alone does not erase memory. The production redraw
shuffles, removes the old grants, increments the mulligan count and starts the
next bottom choice. Ordered selection is atomic: a partially submitted or
rejected choice cannot create a remembered prefix.

The sampler first satisfies the recipient's known identities and positions,
then completes remaining cards from the authorized unordered deck inventories.
The materializer binds each other player's required remembered positions to
those independently sampled cards. This creates hypothesis-owned private
knowledge, not a revelation of the real opponent's chosen cards. Once the
hypothesis fixes its library order, this narrow memory derivation needs no
additional arbitrary memory table or random choice.

Install per-object identity/face/existence plus `POSITION` grants through the
shared production knowledge owner. Do not grant whole-region `ORDER`. The
independent engine then owns ordinary draw, zone-exit, shuffle and reorder
revocation. Different sampled worlds may have different remembered identities,
but all must satisfy the same public memory constraints.

## Admission and reconstruction obligations

The stronger memory profile must validate all of the following:

1. Exactly one valid canonical opening state per player, with the supported
   two-player rules, opening status and current timing agreeing.
2. A successfully pinned basic/printed-creature execution closure with no
   additional reachable library or knowledge mechanics.
3. Public card conservation and a complete legal decklist-conditioned hypothesis.
4. Exact recipient knowledge: known library cards and positions agree with the
   derived surviving bottom group. Reject unexplained additional grants under
   `StandardMulliganOnly`; do not silently call them complete memory.
5. Every hypothetical actor receives the appropriate grants for that world's
   cards, and independent production initialization retains the public opening
   state even after opening has finished.

Normal own-hand access comes from production setup. Extra reveal, temporary,
component-tracking, foreign-control or region-access semantics require a later
memory profile. Existing synthetic tests that inject such facts can continue to
exercise the lower-level knowledge adapter; they do not prove admission under
this stronger lifecycle claim.

Unsupported reasons must depend only on the permitted observation, explicit
public prior and immutable profile. Two roots with identical permitted facts
must receive the same reason, even if actual opponent grants differ. A memory
basis cannot certify arbitrary externally mutated engine states as reachable
ordinary games. General setups must supply an appropriate public lifecycle
basis before claiming that stronger guarantee.

## Native ownership and tests

`simulation.rs` owns the typed public fields and basis. The opening projection
and `simulation_opening_root.rs` own the single public opening-state conversion
and timing checks. A separate `simulation_memory.rs` should own bounded memory
constraints, their validation and the grant plan. `materialize.rs` applies that
plan to its own fresh engine; it does not read another actor's authoritative
knowledge. The existing knowledge and zone reducers remain the lifetime owners.
The sampler reuses the same validated positional constraints.

Required evidence before advertising this profile:

- Real two-mulligan games observed separately by both players, with fresh import
  after each Keep, Mulligan, ordered bottom selection and first normal draw.
- Complete serialized hidden twins: vary private hand/library identities and
  order, allocations, RNG and actual opponent grants; preserve the public facts
  and compare export, admission reason and candidate root actions.
- Two sampled worlds with the same recipient observation but different opponent
  remembered card identities. Verify each actor sees only its own hypothetical
  memory and that neither world's grants affect its sibling or the live game.
- Remembered bottom cards surviving top draws, becoming known hand cards when
  drawn, and disappearing on the real next mulligan shuffle. Reject out-of-range
  positions and inconsistent recipient memory.
- Wrong player, stale decision, foreign/duplicate/empty selection and exhausted
  work tests preserve the parent root and live durable transaction. A valid
  bottom operation remains clone-safe and resumes through the shared executor.
- Native/WASM observation and actor-key parity, plus complete search-driven
  games that re-export and independently import at every decision.

## General knowledge lifecycle after this profile

Reveals, tutors, rearrangements, scry-like choices, hidden-zone returns and
control effects invalidate the bottom-count shortcut. Add explicit permitted
lifecycle evidence before admitting them. The evidence must distinguish public
card-count/order changes, recipient-known identity and position constraints,
and unknown private choices. It must include grant scope and expiry semantics
without exposing live object, component or grant IDs.

Hypotheses can then carry explicit per-actor knowledge assignments keyed to
hypothesis-local cards, constrained by that public evidence. Public action replay
may supply the evidence where reconstructing a semantic root would omit history
needed by production rules. Do not infer the missing transcript from a trusted
checkpoint or query the opponent's real knowledge to decide admission.

## Next card increment: fixed activated damage

After the memory milestone, add a separate declared-inventory effects profile
for ordinary tap abilities that deal fixed damage to one target, starting with
Prodigal Sorcerer against the existing creature/basic-land pool. This tests the
reported block-then-ping, useful lethal damage and face-damage decisions using
actual production effects. It is a small mechanics increment, not support for
all Revised cards.

Admit the typed compiled activation cost, timing, target schema and effect
program, with their canonical descriptors and capability declarations. Do not
classify mechanics by card name or parse rendered rules text. Keep the existing
profile unchanged. The initial fixture needs one fixed damage amount, one legal
creature/player target and a tap cost; variable/divided damage, prevention,
replacement, triggered effects and additional cost kinds remain separate gates.

Extend semantic actions for the production `ActivateAbility` and `ChooseTargets`
owners. Export recipient-owned pending activation/target intent separately from
public committed stack choices. Introduce a typed activated-stack entry with
public source facts, controller, ability ordinal and locked public targets.
Snapshot handles refer to observed cards; a departed source needs explicit
public last-known facts, not its hidden ID, captured registers or checkpoint.

Reconstruct a witness through ordinary activation, target selection and payment
commands in the independent engine. Production rules own summoning sickness,
tap costs, targeting, priority, damage, state-based deaths and resolution-time
legality. Never copy a live in-flight cursor, locked cost, payment record,
captured VM state or private continuation. Final root equality and next-command
parity are both required.

Start with source-present roots to validate the complete activation transaction.
Do not advertise closed-loop coverage until source departure, invalidated
public targets and multiple response-stack entries are represented too. Those
can arise when another damage ability responds, so they cannot be dismissed as
rare after both decks can activate damage. Any temporarily unsupported public
root must remain an explicit unavailable result.

The gate should include a fresh-import-every-choice activation, a newly cast
Sorcerer that cannot tap, block-then-ping before combat damage, killing an already
damaged creature, lethal face damage, a departed/invalid target, source departure
with its ability still on the stack, low-work continuation and sibling isolation.
Compare production live and independent execution rather than an invented damage
calculator. Only then run tactical minimax fixtures and representative complete
duels under the new profile.
