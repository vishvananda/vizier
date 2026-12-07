# Scheduled steps and player scope

Status: active

Implementation is complete; combined release verification remains pending.

Owner: the M5-B backend consolidation lane. This now ships through the
[combined 163-card ATQ/ARN release](../early-expansions.md), including the separately
implemented Shahrazad lane.

## Defect and representation

The scheduling audit found that `BeginningOfNextDrawStep` has two meanings
across the pipeline. The renderer and generic clause parser say the next draw
step. The runtime registration, `RuleTag(603_008)`, waits for the delayed
effect controller's draw step. Nafs Asp needs the latter behavior. The crossed
source-schedule tests introduced during consolidation prove compilation and
rendering, but do not distinguish these two runtime boundaries.

Replace the bundled boundary enum with typed step and player-scope operands.
The existing step domain contains end of combat, end, and draw. Player scope
is any player or the effect controller. Reuse `DurationPlayer::EffectController`
for a controller-relative boundary; an absent player constraint means any
player. Keep duration expiry separate from delayed-trigger registration.

Retain the old stable tags and add the missing combinations within the current
unpublished IR 90 boundary:

| Tag | Step | Player constraint |
|---|---|---|
| 1 | End of combat | Any player, unchanged |
| 2 | End | Any player, unchanged |
| 3 | Draw | Effect controller, unchanged |
| 4 | Draw | Any player |
| 5 | End of combat | Effect controller |
| 6 | End | Effect controller |

Give the typed boundary one stable-tag encoder/decoder in the rules package.
Both semantic hash callers and the cardpack codec must use it. Unknown tags
remain errors. Preserve the current tags and event bytes for Nafs Asp and the
other published consumers. Record the added contracts in the coordinated
migration ledger; do not bump the unpublished tuple again for this correction.

The runtime maps these operands to the shared boundary selector and controller
predicate. Preserve existing registration tags 35, 603007 and 603008. Reserve
603010 for any-player draw, 603011 for controller end-of-combat, and 603012 for
controller end. Do not add card callbacks, a second scheduler, or a separate
cleanup path.

## Compiler and rendering completion

- Parse step and player scope once. “The next draw step” and “your next draw
  step” must produce different typed values. Cancellation changes the scheduled
  controller to the affected player; it must not imply a step or scope.
- Render the scope from those operands. Use “their” for an affected player's
  controller-relative boundary and “your” for the ability controller's.
- Review the compliance scheduling fields against their documented meaning and
  the publication history before changing their default scope. Keep the
  existing Nafs Asp authoring convenience on controller-relative draw.
- Finish the object-set renderer: decode the complete selection chain, nested
  conditions, regeneration flag and primary program, then use the linked
  trigger's checked boundary. Remove the subtype-only scan and hard-coded
  Siren's Call timing/conditions. Keep source references and missing bindings
  explicit; unsupported inputs must return coverage diagnostics.

The current uncommitted payload work removes the Nafs Asp whole-clause match,
shares token/life/damage payload rendering, validates linked metadata, and
rejects unavailable delayed bindings. All 23 scheduling tests pass after a
98-second build and a 15.23-second test-only correction build; execution takes
0.25 seconds. Invalid token quantities already reject at source validation;
the regression checks that earlier diagnostic. This evidence does not close
the step/scope or object-set rendering work.

## Acceptance

1. Verify and round-trip all six step/scope combinations. Pin old tag/hash
   vectors and reject unknown encodings and extra program operands.
2. Cross step, scope, immediate duration, delayed payload and cancellation in
   compiler/rendering tests. Include mismatched repeated boundaries and
   unsupported source or player bindings.
3. Use production commands to cross the other player's draw step before the
   controller's. Prove both trigger timing and its payload, including a
   checkpoint/restore and replay. Exercise end and end-of-combat scope through
   the same scheduler. Cancellation retains its independent payment witness.
4. Run the 13-consumer characterization, affected foundation/set cases and the
   full native inventory. Compare the complete 1,086-case adapter output with
   the frozen pre-change stream and reproduce existing cardpack bytes.
5. Finish contract review before release preparation. Run the architecture,
   deterministic publication and full reference gates, recording preparation
   apart from test execution. Keep the four reference-group overruns open
   until their measured fixes pass the existing limits.

After this increment, resume the declaration and case review in the
[final delivery audit](../early-expansions.md). The audit, reference budgets,
coordinated publication and push still govern this lane's closeout.

## Step/scope implementation

On 2026-09-07, I replaced the bundled boundary enum with typed step and player
fields and one stable-tag codec. The compiler and renderer now distinguish
global, ability-controller and affected-player wording. Cancellation retains
its explicit player binding. The runtime uses the existing boundary selector
and controller predicate for all six combinations, with the tags listed above.

The generic compliance scheduling fields entered this branch in `09610096f`;
that commit is not an ancestor of the checked `origin/main` at `79aef71f6`.
Their `next_draw_step` spelling now means the next draw step of any player,
matching its documented and rendered meaning. I retained the Nafs Asp
convenience on controller-relative draw. This correction stays within the
unpublished boundary; it does not require a second compliance-language bump.

The focused run passes 59 scheduling tests after an 83-second build. The
production-command regression exercises draw, end and end-of-combat for both
scopes. It checks the stack before resolution, destruction after resolution,
and the absence of a second trigger. It compares complete state and event
batches across production, checked, restored and checked/restored runs, then
checks committed-event replay. Compiler/rendering matrices include the six
boundaries with captured effects, delayed token/life/damage payloads and
cancellation. The verifier and artifact codec tests cover the six tags and
reject unknown encodings. Logs use `target/verify/m5b-schedule-scope-*`.

The first build rejected a 1,506-line test file. I expressed its six codec
cases as a table to stay within the existing limit. Subsequent compile checks
caught enum-pattern and public-API call sites; I updated them before the
passing run. Full native/lint verification, publication equality and the
object-set renderer remain open. The card process and scaffold now require a
cross-player timing witness for delayed steps.

## Object-set completion

Commit `2da2e18d8` replaces the subtype-only scan with complete typed decoders
for the primary program, capture contract, linked boundary and bounded payload.
The renderer consumes selection types/subtypes, controller, token/expansion
filters, nested guards and regeneration. It rejects extra operations, crossed
bindings and mismatched linked metadata instead of silently dropping them.
Immediate attack duration and delayed trigger timing are independent operands.

All 96 selection/condition/timing/regeneration combinations pass, together with
independent attack-duration and malformed-source/IR tests. The existing
step/scope execution test retains all four production/checked and resident/
restored paths and complete replay comparison; it takes 1.76 s in isolation.
All 1,106 combined compliance cases pass. The prior 1,086-case comparison
preserves all non-mana facts; the incoming live-pool observation correction is
recorded in the combined release report. Full native and release gates remain
required before publication.
