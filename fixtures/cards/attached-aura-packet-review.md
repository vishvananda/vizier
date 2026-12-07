# Attached Aura packet review

Base: `f1f4b0daeecb1b9a338ba61a0f80932182831e40`.

Apathy, Alien Symbiosis, Dying Wail and Ordeal of Thassa parse Oracle into typed
rules programs. The changes add a face-local graveyard discard permission and
its opt-in catalog encoding, an explicit shared optional-sequence authoring
shape, and an attached attack composition that captures the combatant separately
from the sacrificing source. Counter thresholds read settled counter events.
Existing action, cost, scalar-decision and zone-change vocabularies are reused.

Canonical program owners are `vizier-content-magic::attached_counter_threshold` and
`vizier-content-magic::attached_upkeep_discard`; renderers refuse changed operands.
Magic owns the selector vocabulary, casting-permission hook and combat capture.
The shared optional authoring envelope lives in `vizier-content-text`.

The selected `foundation.effects.attached_*` and
`foundation.effects.graveyard_discard_*` cases cover positive behavior and
negative boundaries: optional decline, empty hands, the inclusive counter
threshold, source departure, destruction versus sacrifice, other creature death,
bounce, short hands, mandatory discard and mana, foreign cards, ordinary hand
casting and menace with a single blocker.

Local recipient evidence is retained in the existing accepted Rust tests:

- `cardpack::resolution_tests::live_resolution_rejects_separate_number_staging_at_admission`
  covers exact rendering, artifact round trips and damaged program operands.
- `game::tests::casting::resolving_mana_uses_locked_mana_value_and_carries_cast_restriction`
  covers both recipients, independent roots, payment suspension, discard
  disclosure, issued payment actions, stale incarnations and checkpoint replay.
- `game::evaluator::discard_action_tests::singular_discard_hand_preserves_the_explicit_player`
  covers both recipients' wire round trips and independent roots at initial,
  captured-trigger, target, scalar and private-discard suspensions, source
  departure and resolution boundaries. It exercises issued choices and
  checkpoint replay for optional random discard, as well as the captured
  attacking creature and the sacrificed Aura's draw trigger.

PlayerView admission on the unified integration checkout remains unverified.
These local backend proofs do not claim a source-bound unified integration
report or change the lane's pins.
