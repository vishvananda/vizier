# Aura and conditional keyword packet review

Base: `80a9a6bd7fe9e7bfab4be4498d8f6bdee2fc550c`.

Recipient support is **unverified**. No exact unified integration checkout
report covers this packet. Native compliance and backend tests are not
PlayerView admission evidence; the lane pins remain owned by integration.

The compiler and rules-text owners compose existing Aura attachment, granted
activation, self-return, sacrifice and conditional keyword shapes for Hypervolt
Grasp, Guard Duty, Ringing Strike Mastery, Singing Bell Strike, Fire Whip,
Blazethorn Scarecrow and Thornwatch Scarecrow. Granted self-reference rendering
now substitutes only typed self references, preserving target type words.
The assigned `set.*` cases exercise each complete Oracle text. Negative shared
cases cover control and creature-type conditions and departure of the enabling
creature:

- `foundation.effects.aura_granted_damage_rejects_uncontrolled_host`
- `foundation.effects.conditional_haste_rejects_opponents_creature`
- `foundation.effects.conditional_vigilance_rejects_opponents_creature`
- `foundation.effects.conditional_wither_ends_with_controlled_creature`

Ordered power damage changes the executable representation in
`compiler_damage.rs`, its source-blind decoder in `decode_support.rs`, and
`resolution_evaluation_damage.rs`. Each damage instruction uses the reserved
object information capture `DAMAGE_SOURCE_CAPTURE`; `QueryKind::TargetObject`
converts the bound target incarnation to an information reference. The source
uses the existing last-known-capable `ObjectPower` query. Damage is staged
before reading return power. The existing typed continuation owns these
captures, including pending prevention and work suspension, with no new state
or wire field. Missing explicit source captures fail closed.

The source-blind reader also retains the exact legacy power-exchange shape
so published frozen artifacts remain readable. New compilation always emits
the repaired representation; publication owns rebuilding those artifacts.

The reusable rule counterexample is
`foundation.effects.ordered_power_damage_uses_each_creatures_source`: first
wither damage changes return power; the other creature's lifelink distinguishes
its damage provenance. It failed before the compiler/evaluator repair.
Additional positive and negative boundary fixtures are:

- `foundation.effects.ordered_power_damage_aura_leaves`
- `foundation.effects.ordered_power_damage_source_leaves`
- `foundation.effects.ordered_power_damage_target_leaves`
- `foundation.effects.ordered_power_damage_lethal_first_damage`

Integration must check both recipients at the initial state, issued activation
and payment, suspended work and prevention choice, each departure, and both
damage boundaries, including serialized view round trips and independent roots.
The focused continuation test checks exact object incarnations, invalid player
conversion, reserved capture typing and equivalence across work slices; the
source-blind fixed-point tests cover artifact encode/decode and recompilation.
