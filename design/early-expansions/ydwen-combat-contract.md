# Ydwen combat contract

Status: implemented

Focused lifecycle, affected performance, and card admission checks pass.
The [three-card handoff](../early-expansions.md) records the passing full local
gate and remaining coordinated publication. Earlier implementation evidence is in the
[delivery record](../early-expansions.md).

Implement Ydwen Efreet through shared combat facts and typed effects. Preserve
Mijae Djinn's attack-triggered flip and False Orders' current-blocker semantics.
Use the pinned Oracle source in `research/snapshots/oracle-cards.jsonl.gz`.

## Retained blocker history

Add a sorted, unique set of `ObjectReference` values to each attacker assignment
for creatures that blocked that attacker during this combat. Record declared
blocks and effect-created blocks through one helper. Removing a blocker, changing
its controller, or phasing it out preserves this history. Zone changes rewrite
live references to last-known references, so a returned creature has a distinct
incarnation. Retire the history with its attacker assignment or combat.

Bound the sum of retained references at 16,384 per combat, alongside the existing
4,096-combatant limit. Validation requires current blocker pairs to occur in
history and rejects duplicates, invalid references, and oversized histories.
Combat-change validation must reject forgetting an earlier blocker. Hash and
checkpoint the complete set; do not derive earlier participation from the
current blocker graph or replay the journal to answer a query.

Reserve `AttackerAssignment` field 11. Field 10 remains reserved for the removed
damage-assignment ordering. Keep this change inside M5-B's unpublished state 42,
event 32, and hash 30 boundary. Reconcile the subgame worker's committed schema
before publication; do not edit that worker's worktree.

## Trigger and resolution composition

Distinguish starting to block from each attacker/blocker pair. A source that
starts blocking multiple attackers fires its `blocks` trigger once; a source
that later stops and starts blocking can fire again. Keep per-pair combat
triggers for abilities that name the creature blocked or blocking them.
CR 509.3a excludes entering the battlefield already blocking from the source's
`blocks` trigger; the blocker still belongs in the attacker's history.

Parse the source combat event and the coin-flip branches as typed productions.
Compose combat removal, a turn-duration blocking restriction, and making the
eligible attackers unblocked. Determine eligibility from the source's current
blocking assignments and the retained history before removal. Preserve order
in one staged combat update rather than emitting conflicting before/after
snapshots. Keep the blocking prohibition independent from power thresholds.
Render the resulting typed effects without storing the original Oracle clause.

Trigger event tag 12 represents starting to block. Selector tag 23 filters a
supplied object set by its sole blocker incarnation this combat. The selector
accepts an `ObjectSet` and an `Object`, requires candidate-selection capability,
and bounds the input before querying history. Neither operation names a card.
Keep these tags in the unpublished catalog 187 and IR 89 boundaries.

## Required evidence

### Loss-effect representation decision

Use Route B/C within the existing systemic boundary. The current census has
174 `EffectSpec` variants and 79 action kinds. Combat removal cannot clear an
attacker's blocked status, and the power-threshold restriction cannot express
an unconditional blocking prohibition. Add two rule-level actions:

- Action 84, `CreateBlockingProhibition(Object, Duration)`, creates one
  captured-object query restriction for a live permanent. A last-known source
  contributes no new restriction. Reuse the generic duration owner and target
  query-effect construction used by the attack requirement.
- Action 85, `MakeObjectsUnblocked(ObjectSet)`, changes the supplied current
  attackers to unblocked. Bound the set at the call site's item bound, at most
  1,024, and stage the change alongside combat removal in one combat event.

Both actions allow resolution and trigger-resolution programs, require their
declared core-action capability, and never suspend. Charge two base work units
plus one per item. The prohibition exposes rules-authority state; unblocking
exposes public combat state. Preserve other creatures' blocked status and the
retained blocker history. Neither action chooses recipients.

Share a typed related-object selection with `DestroyRelatedObjects`, the
existing source-death consumer. Keep its subject and relation together and add
an ordered filter list. The historical-blocker filter carries an object
recipient. Empty filters preserve the existing destruction program and
semantic hash. `MakeObjectsUnblocked` consumes this same selector. Register
the new generic effect/action variants in the architecture policy; retain the
full-clause ratchet. No new fixture operation is required for the card case.

The `Create` sibling-cluster review keeps these operations distinct: an attack
requirement names an attacker or defender and affects obligation scoring;
blocking prohibition names one object and affects legality. They share query
effect construction and durations, not an action with untyped query-tag inputs.
The architecture policy registers that decision in both existing `Create`
clusters. Query restriction tag 54 carries the blocking prohibition.

Keep action tags 84/85 and semantic effect/filter tags 177-179 in the
unpublished IR 89/catalog 187 boundary. Recheck the subgame lane's allocations
before integration. Exercise both actions' operands, work and item bounds,
artifact encoding, source retirement, duration expiry, and composed combat
events before card admission.

Prove both flip outcomes; one and multiple simultaneous blocks; earlier blockers
that leave before resolution; repeated blocking and source-incarnation changes;
and restriction expiration. A lone blocker can make the attacker unblocked;
an attacker with another earlier blocker stays blocked after that blocker leaves.
Keep the opponent's combat damage and the source's tap state in the set evidence.

Check malformed history, rollback, checkpoint, replay, and both committed and
checked state roots. Preserve False Orders and Mijae Djinn in the focused gate.
Measure the changed combat path and update its operation/heap evidence before
the shared batch publication. Do not rerun the unchanged reference probe that
already reached the 120-second test-only cap.

The loss-branch audit also covers a departed source. `AsTarget` now invalidates
only its target output for a last-known object. Dependent target mutations are
skipped; the original object remains available for relation/history queries
(CR 608.2h) and unrelated effects continue.

### Temporary absence and information snapshots

The lifecycle regression exposed two phasing gaps: the phase-out planner kept
combat assignments, and the engine captured information only during zone changes.
Capture the same typed `LastKnownState` before phasing. Remove combat assignments
after observing the whole phasing group; retain each attacker's blocker history.

Event/hash tag 43, `ObjectInformationCaptured`, appends a snapshot without
retiring the object's identity. The subgame lane owns event tags 40-42. Register
designation kind 6 for a last-available-information reference while the object
remains phased out. Use the existing typed object reference and designation
codec. Clear that link on phase-in, keep the historical snapshot for replay,
and resume current information queries. A snapshot need not identify a retired
object. The reducer rejects phasing transitions without the matching snapshot.
Keep this work in the unpublished state/event/hash 42/32/30 boundary.

Bind resolution object inputs through this shared information lookup. Compare
combat history by runtime incarnation, since temporary absence and later zone
departure can produce different snapshots of the same incarnation. Do not infer
the last blocking assignments from the history set: a creature can stop blocking
before it phases out. Check phase-in before resolution, both flip outcomes,
checkpoint/replay, malformed capture, and rollback. Retain Tetravus's creator
selection and Oubliette's attached-group phasing in verification.

### Current combat membership

The source-return regression preserves the departed incarnation's information
without restricting the returned object. The control-change regression exposes
a separate missing rule: changing control must remove a creature from combat
(CR 506.4). Reconcile current combatants after characteristic-affecting mutation
groups, before subsequent boundary work or priority. Use the combat assignments
as the candidate set and scope the work to games named by those mutations.
Remove a combatant whose current controller differs from its assignment, or
that is no longer a creature. Keep blocker history and blocked status intact.
Emit the existing `CombatChanged` event through the same reducer; no card
callback or new serialization tag is needed. Count candidate visits and
removals in profiling sessions, and measure O2/C4 plus an affected combat row.
