# Attached characteristic override review

Base: `e1bd30918bcf2bc47075b389d6f2b64357959c09`.

Frogify, Ichthyomorphosis, Kasmina's Transmutation and Reprobation parse Oracle
text into the shared selected-permanent compiler owner. The authoring effects
add type replacement and ability removal to that composition. They lower to
existing `ChangeCardTypes`, `RemoveAllAbilities`, color-set and base-power/toughness
contributions; no engine enum or wire/state schema variant is added.

The runtime owners are `state/characteristics/type_change.rs`,
`static_type_layer.rs`, `static_ability_layer.rs` and `static_source_abilities.rs` in `vizier-magic`.
The content owners are `static_program_selected_characteristics.rs` and
`rules_text/static_selected_override_render.rs`. The artifact and rendered
rules-text round trips are asserted by the retained compiler test
`compiler_static::tests::selected_permanent_effects_compose_selector_and_independent_rules`.

Recipient support is **unverified** on this pre-repin backend lane. There is no
source-bound report from the unified PlayerView integration checkout. Native
cases and cardpack round trips do not claim either recipient's serialized view,
independent root, action handle or payment continuation proof. The recipient
review must cover initial views, issued Aura targets and payment, stack
resolution, changed public characteristics/ability availability, source
bounce and recast, and state-based departure of creatures and their Auras.

Native positive evidence is `foundation.effects.attached_characteristic_overrides_compose`,
`foundation.effects.attached_characteristic_overrides_reenter`,
`foundation.effects.attached_characteristic_override_later_removal`,
`foundation.effects.attached_characteristic_override_later_removal_resolved`,
`foundation.effects.attached_characteristic_override_animated_land`,
`foundation.effects.attached_characteristic_override_removes_static`, and
`foundation.effects.attached_characteristic_override_removes_keyword_grant`.
Negative evidence is `foundation.effects.attached_characteristic_override_rejects_noncreature`,
`foundation.effects.attached_characteristic_override_removes_activation`,
`foundation.effects.attached_characteristic_override_later_grant`, and
`foundation.effects.attached_characteristic_override_later_grant_resolved`.
The four assigned set cases instantiate the exact canonical cards and prove
their specific type, color, supertype, subtype, base stats and ability removal
through legal ground blocking. The support shards link the reusable proof.
