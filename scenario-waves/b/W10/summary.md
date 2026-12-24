# Tenth wave of host B (W10)

23 December 2026. Base `4a37ae6e13` (W09, with the landing `9021ca1320`), kit `B12`, tasks `B440` to `B497`.

| | |
|---|---|
| Cards | 696: 683 accepted, 13 parked |
| Cases | 1,621, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 683 cards pass, 0 returned |
| Reader | 1,621 of 1,624 first answers agree. The three differences (Vanguard's Shield, Hedron Matrix, Mindwrack Harpy) are each the reader's own error |
| Audit by the orchestrator | every card of every task read by hand, every reworked card and every card with a changed or removed fact |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`.

- **A combat damage trigger that makes a token and then copies "when you next cast an instant or sorcery spell this turn" stops with `engine fault: program_evaluation`** (603.7a, 707.10): *Sword of Wealth and Power*.
- **An Adventure half with {X} in its cost cannot be cast** (601.2b): *Horn of Valhalla // Ysgard's Call* stops with `engine fault: unsupported_mana_cost`, for X = 0 too. Split cards with X work.
- **"Draw a card. Each player mills two cards." stops with `engine fault: zone_change`** (701.17a, 608.2c): *Ashiok, Sculptor of Fears*. "Each player mills two cards" alone works.
- **Manifest dread as a mode of an instant stops with `engine fault: invalid_resolution_effect`** (701.62a): *Break Down the Door*. As a trigger it works.
- **The target of a trigger that comes from "tap or untap target permanent" cannot be chosen** (603.3d): *Deepwater Hypnotist*, *Warchanter of Mogis* after Twiddle. The trigger is on the stack, every answer is refused. After an untap step it works.
- **"Until end of turn, this creature gets +1/+0 and creatures you control gain trample" loses the duration of the second half** (514.2, 611.2a): *Wargling*. The grammar gives it no end.
- **"If it's a KIND card, you may ..." asks for every card** (608.2c): *Sidequest: Catch a Fish*. Same cause as *The Biblioplex* (W08) and *Territory Culler* (W09).
- **"You may mill four cards. If you do, return up to two Rat creature cards ..." asks for the mill again after the choice, without end** (608.2c): *Ashcoat of the Shadow Swarm*. Without a Rat to choose, or with the mill declined, it finishes.
- **Scry after a library search in the same resolution stops the player view with `Checkpoint(RevealedDraw)`** (701.22a): *Path to the Festival*. Native passes.
- **The player-view export stops with `Graph(IncompleteKnowledge)`** at a choice after hidden cards moved: *Far // Away* (fused), *Rise of Extus* (Learn). Native passes. Same cause as *Feast of Worms* (W04) and *Undercity Plague* (W09).
- **No faults, only no helper card:** *Liu Bei, Lord of Shu* needs a permanent named Guan Yu, Sainted Warrior or Zhang Fei, Fierce Warrior, and the pack has neither.

**For host A, no parked card**

- *Stark's Ingenuity* (B444): "you may pay {X}" with automatic payment stops the player view with `PlayerView autotap; RulesFault(ProgramEvaluation)`, from lands and from the pool. Native pays. Payment by hand works on both boundaries, and the case uses that.
- Turning a face-down permanent face up is refused with `cannot_pay` while untapped lands could pay (605.3a). With the mana in the pool first it works, and the case of *Mastery of the Unseen* does that.

**Extended after the first reading or by a scan.** 45 cards had right facts, but a printed part without a proof: most of them a declined madness cost, an attack without exert, an Equipment or Vehicle limit, or the number of a keyword (firebending 2). They
got a further case, and those that had been read were read again.

**Checks of the whole wave.** All cases that can be reordered pass with their permanents in reverse order, except the parked ones. All cited rule numbers exist.

**Time and tokens.** 110 minutes from the first writer to the last verdict, with at most five writers and two readers. About 12.7 million tokens for the agents: 8.4 million for the first round of
writing, 0 million for the reworked cards and 4.3 million for the readers.
