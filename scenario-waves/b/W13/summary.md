# Thirteenth wave of host B (W13)

24 December 2026 (UTC). Base `eed81f9fe9` (the merge of `045e043f31` of the running landing `pilot/landing32`), kit `B17`, tasks `B570` to `B627` and `R003` to `R009`.

| | |
|---|---|
| Cards | 767: 735 accepted, 30 parked, 2 open |
| Cases | 2,061, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 735 cards pass, 0 returned |
| Reader | 2,057 of 2,077 first answers agree. The 20 differences: seven are random results of a seed, nine are matters of the script form (numbers of tokens, split of the mana pool, counter of the library), four are errors of the reader. No fact contradicts a rule; two facts about the counter of the library were taken out, because no rule gives them |
| Audit by the orchestrator | every card of every task read by hand, every card with a changed or removed fact, 60 cards decided by hand |

**Cards that were parked before.** 64 cards of the tasks `R003` to `R009` pass on the new engine. 60 cards have left `scenario-waves/b/parked/`, where 70 cards are now.

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`.

- **The triggered ability of a token that the card creates never triggers at an upkeep or end step** (603.2, 511.2): *Rekindling Phoenix*, *Relic Robber*, *Rite of Belzenlok*, *Rite of the Raging Storm*, *Delina, Wild Mage* ("At end of combat, exile this token"). Five cards, one cause.
- **Unlocking the other half of a Room stops with `engine fault: event_apply`** (709.5e): *Dazzling Theater // Prop Room*, *Dollmaker's Shop // Porcelain Gallery*.
- **An ability that works in the graveyard also triggers on the battlefield** (113.6m): *Interceptor, Shadow's Hound*, *Syrix, Carrier of the Flame*.
- **An Aura that is put onto the battlefield does not ask what it enchants** (303.4f): *Armored Skyhunter*, *Rise to Glory*.
- **An ability on the stack as a target**: *Deny the Witch* stops with `program_evaluation` (113.7a), *Mister Fantastic* with `event_apply` when it copies a triggered ability twice (602.2b).
- **"Loses all abilities" in the same effect as the type change** (613.6): with *Spark Rupture* the loyalty ability of an animated planeswalker can still be activated.
- **Lifelink of an instant or sorcery spell gains no life** (702.15b): *Radiant Scrollwielder*. The same for the coin flip of *Chance Encounter* (705.2): no luck counter.
- **Choices**: devour of a token with the creatures (702.82a, *Dragon Broodmother*); which of two creatures gives the counter that is the cost (602.2b, *Hexavus*); X of a spell that *The Scarlet Witch* makes cheaper (601.2f); the bottom of the library after a revealed noncreature card (701.20b, *Garruk, Savage Herald*).
- **One card each**: *Amy Rose* (608.2c: X is read before the Equipment is attached), *Nalfeshnee* (707.10: `event_apply` when a permanent spell with two parts is cast from exile and copied), *Miles Morales* (701.27a, known cause), *Mineshaft Spider* (701.17b, known cause), *Assault on Osgiliath* (611.2c, known cause), *She-Hulk* (118.7e, known cause).
- **Only the player view stops**: *Aleatory* and a token of *Delina* (`IncompleteKnowledge`), *Izzet Chemister* (`InvalidObservation` at the second free cast), *Theater of Horrors* (`InvalidAction` at a land from exile).
- **Grammar**: *Keldon Twilight* (608.2i): "if no creatures attacked this turn" forgets a creature that attacked and died.

**For host A, no parked card**

- When both players lose at the same time (*Jace Beleren* +2 with two empty libraries) the engine panics at `crates/vizier-magic/src/game/query_context.rs:678`.
- Abilities with "pay half your life" (*Lurking Evil*, *Murderous Betrayal*) and *Corpseweft* need `variable x = N` in the script.
- *Seed of Hope* and *Rapid Rescue* (608.2d), *Stonehewer Giant* (608.2c): the engine asks a question that the rules do not ask. The accepted cases avoid it.

**Open, no fault.** *Kashi-Tribe Elite* needs a second legendary Snake and *Teferi's Wavecaster* the card *Teferi, Timeless Voyager*; neither is admitted on this base.

**Checks of the whole wave.** The scans for menace, "one or more", "in your graveyard" and "if you control" leave no required point open. The kit tests pass.

**Time and tokens.** 110 minutes from the first script to the last verdict, with five writers and one or two readers. About 15.2 million tokens for the agents: 9.6 million for writing and 5.6 million for reading.

**Added later.** 3 cases that show the exiled card face down (406.3): *Gonti, Lord of Luxury*, *Klaw, Master of Sound*, *Bomat Courier*. A blind reader confirmed them.
