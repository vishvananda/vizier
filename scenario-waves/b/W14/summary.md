# Fourteenth wave of host B (W14)

24 December 2026 (UTC). Base `eed81f9fe9` (the merge of `045e043f31` of the running landing `pilot/landing32`), kit `B18`, tasks `B628` to `B685`.

| | |
|---|---|
| Cards | 696: 669 accepted, 23 parked, 4 open |
| Cases | 1,594, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 669 cards pass, 0 returned |
| Reader | 1,588 of 1,600 first answers agree. The 12 differences: seven are the order of library cards, one is the result of a die, one is a matter of the script form (which spells still wait on the stack), three are errors of the reader. No fact contradicts a rule |
| Audit by the orchestrator | every card of every task read by hand, every card with a changed or removed fact, 40 cards decided by hand |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`, where 92 cards are now.

- **Last known information** (603.10a, 608.2h): *Kodama of the Center Tree* counts the Spirits after it has left the battlefield; *Faller's Faithful* no longer knows that the destroyed creature was not dealt damage.
- **A land played from face-down exile has no characteristics** (305.1, 406.3a): *Black Cat, Cunning Thief*, *Kheru Mind-Eater*.
- **A cost that removes a counter from one of several permanents** (602.2b, known cause): *O'aka, Traveling Merchant*, *Soul Diviner*.
- **One card each**: *The Fantastic Four* (700.2: a mode that another trigger chose this turn is offered again), *Postmortem Lunge* (107.4f: a Phyrexian symbol beside X cannot be paid with life), *Hymn of the Wilds* (315.5: a conspiracy in the command zone has no effect), *Ever After* (608.2c: `event_apply` with two targets), *Basalt Golem* (509.1h: `program_evaluation` when a creature blocks it).
- **Lowering**: *Storm of Forms* (707.10: the cast trigger is unsupported), *Navigation Orb* (608.2c: the second card that was found stays in the library).
- **Only the player view stops**: `IncompleteKnowledge` for *Perception Bobblehead*, *Reversal of Fortune*, *Taj-Nar Swordsmith*, *Demilich*; `InvalidAction` for *Lich-Knights' Conquest* and for the land of *Hedonist's Trove*; `InvalidObservation` for the second free spell of *Doom Reigns Supreme*.
- **Grammar**: *Opal Acrolith* (205.1a: "becomes an enchantment" keeps the creature type), *Caves of Chaos Adventurer* (611.2a: a permission for the turn is read as a play during the resolution).
- *Keeper of the Lens* (708.5) stays in the kit: no fact can state what a player may look at.

**For host A, no parked card**

- "Create a token, then attach this Equipment to it" (*Dwarven Shortsword*, *Kyoshi Battle Fan*, *Ancestral Blade* and seven more) asks which token, although there is only one. The scripts answer the question, so a repair must change them.
- The player view cannot pay by itself for a spell that is cast from the exiled cards of an opponent (`InvalidInFlightCast`); the scripts pay by hand.

**Open, no fault.** *Dark Supplicant*, *Ral's Dispersal*, *Liberating Combustion* and *Ethereal Elk* each name a card that is not admitted on this base.

**Checks of the whole wave.** The scans for menace, "one or more", "under its owner's control" and crew leave no required point open. The kit tests pass.

**Time and tokens.** 102 minutes from the first script to the last verdict, with five writers and two readers. About 13.6 million tokens for the agents: 9.2 million for writing and 4.4 million for reading.

**Added later.** 1 case that shows the exiled card face down (406.3): *Connecting the Dots*. A blind reader confirmed it.
