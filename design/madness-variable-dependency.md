# Variable Madness real-card dependency

Status: active

`foundation.madness.variable` and `foundation.madness.variable_unpayable`
exercise choosing X for an alternative Madness cost and rejecting a choice
above the available mana. The source is a local creature with `Madness {X}{B}`;
its battlefield assertion also depends on that creature resolving. The earlier
real-card Madness packet covers fixed and zero costs but cannot replace either
variable-cost proof.

The pinned `oracle-2026-08-22` snapshot contains these printed candidates:

| Card | Oracle ID | Printed cost | Madness cost | Printed spell effect |
| --- | --- | --- | --- | --- |
| From Under the Floorboards | `a1fc4269-f3e4-4a59-849d-aa1727eef23a` | `{3}{B}{B}` | `{X}{B}{B}` | Creates three tapped 2/2 Zombie tokens and gains three life, or X of each when the Madness cost was paid. |
| Welcome to the Fold | `b8647f54-f50b-4bc6-bd44-fda25ef189fa` | `{2}{U}{U}` | `{X}{U}{U}` | Takes control of a target creature within a toughness limit of two, or X when the Madness cost was paid. |
| Avacyn's Judgment | `f3ae58ed-8ef7-4e0a-945f-1f622157236b` | `{1}{R}` | `{X}{R}` | Divides two damage, or X when the Madness cost was paid, among chosen targets. |

All three are absent from the admitted supported-playtest card sources. The
checked-in SOI card-support records mark them `unsupported`; the SOI audit
reports `unsupported_syntax`, `unsupported oracle ast operands` for each. That
diagnostic does not identify the individual unhandled operand, so it does not
establish whether the blocker is the variable keyword cost, the conditional
printed effect, target selection, or a combination. The audit did not admit the
full card, and no later compilation or runtime proof is claimed here.

The follow-up must compile the complete pinned Oracle source through the normal
Oracle Grammar candidate-admission path, not a shortened Madness-only card.
It must then prove the printed spell's ordinary and Madness branches, X choice,
underpayment refusal, and native/PlayerView parity. Retain the existing local
creature proof internally if its creature-resolution assertion remains useful;
a real spell's effect assertions must establish its own distinguishing behavior.
