# Multiplayer continuation follow-up

Status: active

Updated: 2026-09-07

Scheduling: parked follow-up; not a gate for the current mainline sync.

Follows Shahrazad admission. The owner has separated remaining multiplayer
support from essential continuation consistency. Keep the existing verified
departure fixes, but do not extend multiplayer behavior as part of this release.
In an ordinary two-player game, elimination ends the game; these handoffs matter
when a player leaves a game that still has multiple participants. A two-player
child game can also end and return to its parent, which remains part of the
tested subgame path.

## Release boundary

Ship Shahrazad's tested two-player path now. Its fourteen portable foundation
cases and card case cover fresh setup, mulligans, child play, nested games,
return and shuffle, changed ownership, deferred parent triggers and rounded-up
half-life loss. Native tests add rollback, hidden information and interrupted
checkpoint/replay coverage. This is not a claim of complete multiplayer support.

The release still requires normal cardpack admission, regenerated publication
artifacts, the full correctness gate and a compatible browser/server rollout.
This decision supersedes the earlier requirement to finish every multiplayer
and variant case before admission in [subgames](subgames.md) and
[runtime isolation](game-instance-isolation.md).

## 1. Finish departure during pending decisions

Inventory every pending-decision kind against CR 800.4f–h. Record whether the
departing player is the controller, chooser, cost payer, source owner or target.
Start with nonterminal three- and four-player games; repeat representative
cases inside a child game so parent state cannot satisfy a child query.

Already covered: surviving mana/life/counter payments, target-choice authority,
surviving stored-number choices and replacement of a departed stored-number
chooser. The latter preserves the original ability controller and can select
another answerer after a second departure. Do not assume this covers every
object, order, mode, optional-action or replacement choice.

### Handoff inventory

The staged-evaluation work adds the following coverage. These rows describe
tested cases, not complete support for each decision family.

| Family | Covered | Remaining |
|---|---|---|
| Stored-number choice | Original controller retained; another answerer can be selected after departure | Repeat representative cases in child games |
| Non-payment source choice | Surviving chooser retains legal choices when another player leaves | **Confirmed gap:** replace a departed chooser through the rule-defined handoff |
| Discard and library placement | Surviving chooser retains partial discards, pre-draw library selection and post-draw placement | Departed chooser and repeated departure at each selection/answer stage |
| Draw replacement | Applied skip survives source departure; unselected departed source disappears; library selection composes with later skip choices | Candidate changes beyond these removals; departed draw recipient |
| Damage replacement | Applied prevention survives source departure; unselected departed source disappears; departed recipient does not take damage or inherit the next choice | Multi-recipient batches with further source/controller departures and child-game isolation |
| Mode, object order and optional action | No new completeness claim | Inventory each stage, costs versus non-costs, opponent eligibility and repeated departure |

The confirmed source-choice gap is in
`game/resolution_evaluation_departure.rs`: concession does not hand off a
non-damage request whose chooser is departing. Reuse the stored-number path's
shared chooser selection (`resolution_number_player.rs` and
`RulesQuery::surviving_rule_chooser`). Preserve the original controller, source
incarnation and effect recipients; a replacement answerer is not a new
controller. No proxy-chooser implementation has been started.

### Audit items, not reproduced defects

- Check subsequent draw, discard and life changes addressed to a departed
  player. Some helpers distinguish a stored player record from a missing one,
  rather than checking participation. Start with `resolution_evaluation_draw`,
  discard candidates and `effect_creation::life_change_mutation`. Reproduce any
  failure before changing semantics; do not redirect effects to the answerer.
- Exercise granted/removed abilities, control changes and replacement-option
  reindexing. In particular, distinguish a completed draw occurrence from a
  newly offered candidate on an occurrence that previously needed no choice.
- Extend simultaneous damage cases across surviving recipients, removed
  counter-backed shields, deferred life gain and multiple departures. Existing
  selected/unselected-source tests do not prove every combination.
- Repeat representative pending requests inside child games and across nested
  return. Distinguish terminal cleanup from nonterminal handoff, and prevent
  parent objects or players from satisfying child queries.

Evidence and regression locations are recorded in
[staged evaluation](../backend-staged-evaluation.md). Keep confirmed failures
separate from these audit hypotheses when assigning follow-up work.

### Implementation contract

For each remaining family:

- Recompute candidates and bounds from the reducer-staged state. Preserve legal
  earlier choices and the exact resolving incarnation, including required LKI.
- Treat costs of a departed player as unpaid. Replace other required choosers
  through the rule-defined controller/turn-order procedure, selecting an
  opponent when required and possible. Never silently answer for the player.
- Handle a second departure before selection or before the answer, including
  the distinction between a surviving game and a terminal one.
- Reject stale or unauthorized answers without mutation; retry admitted commands
  idempotently. Compare uninterrupted, checkpoint-restored and replayed results.

Extend the existing typed continuation and shared refresh/validation path.
Do not add per-card departure handlers, a second executor or reset-field lists.
Close one decision family at a time with focused tests; batch the full gate at
integration boundaries.

## 2. Exercise the actual host handoff

Drive browser frames through the Game Durable Object while accepted work is
running, including child return followed by parent aftermath. Verify that its
durable deferred-input queue preserves the original bytes, revision and event
fences across restart. Stale input must be rejected, not rebased onto a new game.
Test duplicate delivery and two connections with competing actions.

Bring the local browser host's busy-input behavior into the same contract. It
currently rejects busy work rather than using the hosted deferral path. Keep
transport buffering separate from engine command admission; never cancel an
accepted transaction to make room for a concession.

## 3. Add explicit variant setup and return policies

Team subgames remain unsupported at entry. The model already stores
`starting_shared_life`; use it when reviewing the shared setup constructor,
team topology, loss/win rules, shared turns and child starting resources.
Do not derive starting life from the parent's current life.

Audit command and supplementary zones and nontraditional cards against CR 729
and the enabled variant rules. The current return pass handles physical cards
generally; special return destinations need explicit policies before those
variants are admitted. Test nested return and changed ownership under each
policy. Unsupported variants should fail explicitly, without partial mutation.

## 4. Close the scoped-access audit

Finish the remaining coordinator/raw-access inventory in the isolation plan.
Keep ordinary rules consumers on a game/flow-scoped query. Match-level ownership,
physical-card identity and immutable history remain narrow shared services.
Add structural checks for new fields and tests that retirement drops all live
payload families together. Measure index/lookup costs with CPU as well as wall
time on a loaded host; report production performance only from release builds.

## Acceptance and ownership

This is shared engine foundation work, not further Shahrazad-specific IR.
Use the current pinned rules and compliance style. Portable checks assert life,
participation, zones, visible choices and results. Keep cursor/queue internals
in Rust/host tests; add no single-card extension facts.

Update the decision-family matrix above as work starts. Each completed row
needs a regression, its semantic neighbors, checkpoint/replay evidence and an
explicit list of unsupported variants. Run the full gate after each consolidated
batch and coordinate any stored-format changes before merging with card workers.
