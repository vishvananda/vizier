# Attached Aura packet review

Base: `5e676eb5f1d7760c1935ec14fa03b178ca82a67a`.

The packet parses Wurmweaver Coil, Take Possession, Mechanized Production and
Crackling Emergence from their assigned Oracle sources. Existing enchant
representations remain in use for previously supported land and creature
controller predicates. The shared selection grammar reads the new subjects;
Magic supplies their words and interpretation.

The new artifact name-group rule evaluates the resolved battlefield, using
`vizier_engine::query_aggregate::largest_group` with its contract kit. It counts
only the ability controller's active artifacts and permits any matching name
group. Its typed action is tag 245. A directed win uses the existing Magic
completion, team and ante owners. Copying uses the existing counted copy
proposal and copiable-value owner. Resolution uses the current attachment,
falling back to the captured incarnation after departure.

The destruction hook composes the new static restriction (tag 133) with umbra
armor and regeneration. It sacrifices the Aura through the ordinary sacrifice
request owner, preserves damage, and creates an ordinary keyword effect until
end of turn. Effect destruction, lethal-damage state-based actions and issued
replacement choices use the same planner. The animation retains land types,
sets base stats and color, and grants haste only while attached.

Reusable native cases:

- `foundation.auras.enchant_green_wrong_color`,
  `foundation.auras.enchant_green_wrong_type`,
  `foundation.auras.enchant_green_pump_sacrifice`.
- `foundation.auras.attached_artifact_copy_win`,
  `foundation.auras.attached_artifact_copy_below_threshold`,
  `foundation.auras.attached_artifact_other_name_group`,
  `foundation.auras.enchant_artifact_rejects_opponent`.
- `foundation.auras.attached_copy_after_artifact_departure`,
  `foundation.auras.attached_copy_after_aura_departure`,
  `foundation.auras.attached_copy_uses_current_attachment`.
- `foundation.auras.attached_land_animation`,
  `foundation.auras.attached_land_sacrifice_indestructible`,
  `foundation.auras.attached_land_replacement_choice`,
  `foundation.auras.attached_land_indestructible_expires`,
  `foundation.auras.attached_land_lethal_damage`.

Take Possession additionally uses the retained control/departure and split-second
spell, nonmana-activation and mana-activation foundations selected in its shard.
The retained compiler test checks artifact encode/decode/re-encode and complete
rules-text rendering. The native fixture test checks each new paired case and
retained journal replay. Existing destruction/regeneration tests remain enabled.

Recipient impact: the target conjunctions and characteristic layers compose
existing vocabulary. The name-group action and the destruction replacement add
typed behavior and affect resolution and replacement-choice boundaries. There
is no source-bound unified-integration PlayerView report for this packet.
Recipient admission, both serialized recipient views and independent recipient
roots are **unverified** on this lane. Native evidence is not PlayerView
admission. The packet changes no lane pin or serialization version constant.
