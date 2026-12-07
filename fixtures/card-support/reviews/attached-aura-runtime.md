# Attached Aura runtime packet review

Base: `042bc9693af3864422f6612a58889788afbdcff7`.

The packet introduces representations in `vizier-content-magic`: attachment Aura/Equipment counts,
attached-object damage redirection, attached damage-history death subjects, and enchanted-object
combat-damage subjects. `vizier-rules::ActionKind::ResourceProduction` is a new stable action tag with an explicit
`ResourceLifetime` operand for step, phase, or turn expiration.
The Magic evaluator uses the existing `ManaExpiry::Turn` state representation. No state codec,
wire protocol, continuation structure, or version constant changes.

The death trigger retains the enchanted incarnation instead of the dying victim. Combat mana
retains its positive damage amount; existing combat-draw captures keep their player-only shape.
The capture schema accepts each correct tuple and rejects the other tuple in the retained engine
trigger regression entry point. Life doubling queries the damaging incarnation's controller and
life total at resolution through existing typed queries and proposals.

Native positive and counterexample proof is provided by:

- `foundation.attached-aura-runtime.attachment-count-redirect`: attachment movement changes the
  count, while damage to the other player remains with that player.
- `foundation.attached-aura-runtime.combat-turn-mana`: spend the full damage-derived quantity
  after crossing out of combat.
- `foundation.attached-aura-runtime.noncombat-no-mana`: noncombat damage cannot pay that spell.
- `foundation.attached-aura-runtime.attached-damage-history`: a later death rewards the enchanted
  damager, while an unrelated death and the dead victim receive no counter.
- `foundation.attached-aura-runtime.flying-rejects-ground-blocker`: a ground creature cannot block
  the enchanted flying creature.
- `foundation.attached-aura-runtime.attached-double-life`: double strike causes two separate
  life-doubling resolutions.

PlayerView recipient support is **unverified** on this checkout. The native proofs and capture
schema assertions do not claim recipient admission. The unified integration checkout must supply
its source-bound report for both recipients, serialized view round trips, independent roots, and
issued actions/payment boundaries before recipient support is reported as validated.
