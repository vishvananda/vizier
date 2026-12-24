# Sixth wave of host B (W06)

23 December 2026. Base `5ae7e8e41b` (W05, with the landing `9021ca1320`), kit `B08`, tasks `B208` to `B265`.

| | |
|---|---|
| Cards | 696: 690 accepted, 6 parked |
| Cases | 1,433, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 690 cards pass, 0 returned |
| Reader | 1432 of 1438 first answers agree. The 6 differences: four slips of the reader (*Tawnos's Tinkering*, *Fleeting Reflection*, *Surge Mare*, *Bast, Panther Goddess*), and twice only the order in which the tool lists two kinds of mana (*Everglades*, *Jungle Basin*). No expected fact changed because of them. |
| Audit by the orchestrator | five or more cards of every task, every reworked card and every card with a changed or removed fact |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`.

- **Lethal damage ignores the other attackers** (702.19b, 510.1c): *Urza's Engine*. Two attackers with trample in one band are blocked by one 1/1. The first one assigns the lethal damage, the second one may
  then assign all of its damage to the player. The engine answers `illegal_combat_damage_assignment`: it looks at each attacker alone.
- **The largest payable X ignores a discount that depends on the target** (601.2f): *Torch Breath*. X = 3 at a blue creature costs {1}{R}, and the engine answers `chosen X is not payable for this spell`.
  With two mana more the cast is legal and leaves these two mana.
- **A trigger that works from the graveyard is missing** (603.2, 113.6m): *Centaur Vinecrasher*, "whenever a land card is put into a graveyard from anywhere". Nothing goes on the stack. When this is repaired, the
  script needs `A payment auto;` as its last line.
- **`engine fault: event_apply` when a creature gets a counter and phases out** (122.1, 702.26b): *Slip Out the Back*, for a creature of either player.
- **A reflexive trigger takes no target after an automatic sacrifice** (603.12): *General Traag, Heart of Stone*. "You may sacrifice another artifact. When you do, ... target creature": with exactly one other
  artifact the engine picks it by itself, and then the target cannot be given. With two artifacts the same script works.
- *Compleat Devotion* is no fault: kit `B08` had no creature with toxic. The next kit has one.

**For host A, no parked card**

- `engine fault: event_apply` when a token enters "tapped and attacking" under a player who is not the attacking player. By 506.3b it enters and is never an attacking creature. Seen with a changed text of
  *Mardu Ascendancy* ("whenever a nontoken creature attacks") on the turn of the opponent; without "tapped and attacking" the same text works. A search of the printed texts found no ordinary card that gets there.

**For all waves of host B**

- The kit compared a reader's `library.objects` and `stack.objects` without their order. This is repaired. A scan of the answers of all waves found one difference in 59 ordered lists (*Ether Well*, a mistake of the
  reader, checked by hand), and no wrong case.

**Extended after the first reading or by a scan.** Twenty-one short lists of cards had right facts, but a printed part without a proof. They got a further or a stricter case, and those that had been read were read again.
`scn check` of the next kits asks for most of these parts itself: each color of a mana ability, "All ..." and "you control" of an effect on a group, each half of "can't attack or block" and of a second "or",
"nontoken", "or ability", and the kind in "one or more Heroes you control".

**Checks of the whole wave.** All cases that can be reordered pass with their permanents in reverse order, except the parked ones. All cited rule numbers exist.

**Time and tokens.** 109 minutes from the first writer to the last verdict, with at most three writers and one reader. About 12.3 million tokens for the agents: 7.1 million for the first round of
writing, 1.6 million for the reworked cards and 3.6 million for the readers.
