# Attached Aura activation review

Base: `828cebd7f13e733bd7c8249f765d6308edd6ee68`.
Cards: Ocular Halo, Daily Regimen, Torture and Dream Coat.

Oracle parsing reads the attached subject through the shared selection parser
and Magic's `AttachedSubjects` dialect. Counter changes use the existing typed
counter proposal and `UsesAttachedObject` parameter binding. Temporary keywords
use the existing locked target, keyword capture and end-of-turn duration.

Dream Coat composes existing Color and Boolean scalar decisions into a nonempty
choice of up to five colors in `vizier-content-magic::chosen_colors`. The controller
can finish after any color. Padding repeats the last choice; the characteristic
operation takes the union, replaces all former colors and has permanent duration.
The new `SetCapturedColors` contribution creates the registered `SetColors`
operation (effect kind 33) with one object and five color operands. The existing
exhaustive `effect_capture_shape` visitor names every operand. Existing operation
IDs and wire layouts remain unchanged. The ordinary missing-attachment rule also
applies before staged resolution, preventing an invalid scalar decision after the
recipient leaves.

Foundation proof selection:

- `foundation.effects.activated_attached_counter_resolution`: both counter signs,
  repeat activations, reattachment while an activation waits, opposing recipients,
  unaffected witnesses and the departed Aura's last-known attachment.
- `foundation.effects.activated_attached_keyword_locked` and
  `foundation.effects.activated_attached_keyword_expires`: locked recipients,
  source departure, vigilance attacks and cleanup expiration.
- `foundation.effects.attached_color_set_resolution`: two simultaneous instances,
  two colors, all five colors, replacement and persistence after source departure.
- `foundation.effects.attached_color_set_rejects_repeat` and
  `foundation.effects.attached_color_set_resets_next_turn`: refusal within a turn,
  permission on the opposing turn, the single-color path and cleanup persistence.
- `foundation.effects.attached_color_set_source_leaves` and
  `foundation.effects.attached_color_set_recipient_leaves`: source independence
  before the first choice and an empty resolution when the attachment ends.

The four canonical set cases exercise the assigned catalog cards and their printed
mana payments. The retained compiler test also checks exact Oracle rendering,
cardpack round trips and refusal of unsupported subject/duration near misses.

Recipient impact: the color choice adds a contribution/capture composition and a
registered characteristic operation; the counter and keyword paths compose
existing supported shapes. Recipient support is **unverified**. This packet has
no source-bound report from the unified PlayerView integration checkout covering
both recipients, wire round trips, independent roots and issued continuations.
Native compliance results are not PlayerView admission. Worker pins and the
handoff boundary remain with the integration owner.
