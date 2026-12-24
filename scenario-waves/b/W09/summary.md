# Ninth wave of host B (W09)

23 December 2026. Base `c4e7cd7a41` (W08, with the landing `9021ca1320`), kit `B11`, tasks `B382` to `B439`.

| | |
|---|---|
| Cards | 696: 681 accepted, 15 parked |
| Cases | 1,612, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 681 cards pass, 0 returned |
| Reader | 1,617 of 1,618 first answers agree. The one difference is a card discarded at random (*Wild Research*), which nobody can predict. |
| Audit by the orchestrator | every card of every task read by hand, every reworked card and every card with a changed or removed fact |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`.

- **"Amass Orcs 2, then Goblins and Orcs you control gain ..." fixes the group too early** (611.2c, 608.2c): *Assault on Osgiliath*, *Lazotep Plating*. The Army token that the same spell has just made does not get the keyword. Other creatures get it.
- **"If that creature or planeswalker would die this turn, exile it instead" forgets the planeswalker** (614.6, 704.5i): *Scorching Dragonfire*, *Blitz of the Thunder-Raptor*. A planeswalker that falls to loyalty 0 goes to the graveyard. The creature is exiled as it should be.
- **"When enchanted creature dies" with a search stops with `engine fault: program_evaluation`** (603.6c, 603.10a): *Infectious Bloodlust*. The fault comes when the trigger is made, before the player is asked.
- **"You may sacrifice it. When you do, return target creature card ..."** (603.12): *The Falcon, Airship Restored* stops with the same fault text after "yes". Same cause as *Flaxen Intruder* (W04).
- **Ascend on an instant or sorcery comes too late** (702.131a, 608.2c): *Expel from Orazca*. With ten permanents the blessing must be there for the rest of the same spell; the engine gives it only to the next one.
- **"You may counter target spell unless its controller pays {1}" asks for the payment before the "may"** (608.2c, 118.12a): *Complicate*. When the player declines, nobody may be asked to pay.
- **"If it's a KIND card, you may ..." asks for every card** (608.2c): *Territory Culler*, *Wickerfolk Thresher*. Same cause as *The Biblioplex* and *Bucolic Ranch* (W08).
- **Power-up with a hybrid symbol cannot be reduced by the half that was announced** (702.193b, 118.7c, 118.7e): *She-Hulk, Attorney-at-Law*. {6}{G/W} reduced by {2}{G/W} leaves {4} when G is announced and G is reduced; the engine says `cannot_pay`. {3}{W} works.
- **The token of an embalmed card has no "at the beginning of combat" trigger** (702.128a, 707.2, 603.2): *Temmet, Vizier of Naktamun*. The printed card triggers. The token of *Labyrinth Guardian* has its trigger, so it is not every ability of such a token.
- **The player-view export stops with `Graph(IncompleteKnowledge)`** at a choice after hidden cards moved: *Undercity Plague*, *Artistic Refusal*, *Franklin Richards, Ascendant*. Native passes. Same cause as *Feast of Worms* (W04) and *Reno and Rude* (W05).

**For host A, no parked card**

- Cascade puts the exiled cards on the bottom in a random order without raising `library.identity_epoch`. Every other "in a random order" raises it. No accepted case depends on the number.
- The two landcycling abilities of one line have no fixed order: `ability printed 2` is the first one on *Igneous Pouncer* and *Sanctum Plowbeast*, the second one on *Valley Rannet*.

**Extended after the first reading or by a scan.** Thirteen short lists of cards had right facts, but a printed part without a proof. They got a further or a stricter case, and those that had been read were read again. `scn check` of the next kits asks for
three more parts itself: a nontoken creature for "creature **tokens** you control", a condition right after a cost ("{1}{R}: If this creature is a Scout, ..."), and "becomes" for Vehicles "you control".

**Checks of the whole wave.** All cases that can be reordered pass with their permanents in reverse order, except the parked ones. All cited rule numbers exist.

**Time and tokens.** 119 minutes from the first writer to the last verdict, with at most five writers and two readers. About 14.2 million tokens for the agents: 8.2 million for the first round of
writing, 1.6 million for the reworked cards and 4.4 million for the readers.
