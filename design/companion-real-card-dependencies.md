# Real companion fixture dependencies

Status: active

The companion foundation cases exercise the ten different deck restrictions
under rule 702.139. Their subjects must be admitted with their complete printed
Oracle text before the synthetic definitions can be removed. A legal companion
hand action is not evidence that the rest of the card can be dropped.

The source and IDs below were checked against `oracle-2026-08-22`, gzip
SHA-256 `efc6edf7af27e1443e3ede8b8e1e6f23ebd04e6fd7eeff3b670b85238b992c92`.
The ordinary Oracle-input compiler rejected the remaining candidates below
before catalog admission with `UnsupportedSyntax: unsupported Oracle AST
operands`. The ability numbers below are zero-based, as in that diagnostic;
the descriptions identify the affected printed ability, not a claim about
which individual operand caused the rejection. The checked-in IKO audit also
reports these candidates as unsupported.

| Foundation case | Oracle card | Rejected printed ability |
| --- | --- | --- |
| `condition-1` | Gyruda, Doom of Depths `25eaa977-ca85-4f8d-8be5-9297a3edb14f` | Ability 1: on entry, each player mills four, then a qualifying creature among those cards enters under your control. |
| `condition-5` | Lurrus of the Dream-Den `3bc757c1-3adb-4321-8832-8e1cc9e687f7` | Ability 2: once per turn, cast a qualifying permanent spell from your graveyard. |
| `condition-7` | Obosh, the Preypiercer `6985c8a9-9299-461b-8bef-bd2b2c739c11` | Ability 1: double damage from a controlled source with odd mana value. |
| `condition-8` | Umori, the Collector `913383a1-9c0d-40a1-8c5a-b0a8a95c09a6` | Ability 1: choose a card type as it enters. |
| `condition-9` | Yorion, Sky Nomad `e15504a7-2b67-4185-b916-172145f10b19` | Ability 2: exile any number of qualifying permanents on entry and return them at the next end step. |
| `condition-10` | Zirda, the Dawnwaker `7b515c56-7b1e-42a8-82b0-1b30201fb162` | Ability 1: reduce nonmana activation costs by two subject to a one-mana floor. |

The probe used the full pinned `oracle_text`, mana costs, type lines, keywords,
and characteristics with `CardCompilerInput::Oracle` and `compile_inputs`.
Since compilation failed, registering those sources as fixture candidates would
not admit them. Repair and validate the complete card before changing the
corresponding fixture; then retain its existing check and run both native and
PlayerView boundaries. Separate engine support or other printed abilities may
still require work after the first reported diagnostic is fixed.

Keruga, the Macrosage uses its full pinned Oracle source in `condition-4`.
The entry trigger's printed controls cover zero and three draws, including
a qualifying noncreature, the exact threshold, and an opposing near miss.

Kaheera, the Orphanguard is admitted through its complete pinned Oracle source.
The `condition-3` fixture passes in both boundaries; an additional paired test
checks its subtype-union bonus and vigilance, including multiple matching
subtypes, the source, an opposing creature, and a nonmatching creature.

Jegantha, the Wellspring is already admitted with its complete Oracle source.
The converted `condition-2`, `not-declared`, `once`, and `underpayment` cases
passed their existing checks in both boundaries using explicit Oracle IDs.

Lutri, the Spellchaser is admitted from its complete pinned Oracle source.
The `condition-6` fixture and the paired cast and reanimation tests use its
published Oracle ID. The cast test observes two Lightning Bolt resolutions,
and the reanimation test observes only the original spell.
