# Fifteenth wave of host B (W15)

24 December 2026 (UTC). Base `eed81f9fe9` (the merge of `045e043f31` of the running landing `pilot/landing32`), kit `B19`, tasks `B686` to `B733`. With this wave every ready card of host B on this base has scenarios, is parked with a reason, or waits for a card that it names.

| | |
|---|---|
| Cards | 569: 543 accepted, 26 parked, 0 open |
| Cases | 1,601, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 543 cards pass, 0 returned |
| Reader | 1,606 of 1,615 first answers agree. Of the 9 differences, four are the order of the cards on the bottom, two are a random result of a seed, two are matters of the script form (a counter of the library, the kind of a mana), and one pointed at a needless pass in a script, which is gone. No fact contradicts a rule |
| Audit by the orchestrator | every card of every task read by hand, every card with a changed or removed fact, 41 cards decided by hand |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`, where 118 cards are now.

- **"Becomes the target" with an Aura** (603.2): *Spectral Prison* and *Brine Comber // Brinebound Gift* do not trigger when the enchanted creature becomes the target.
- **Transforming a modal double-faced permanent does nothing** (712.9, known cause): *Eddie Brock // Venom, Lethal Protector*, *Jennifer Walters // The Sensational She-Hulk*.
- **Last known information** (603.10a, 608.2h): *Mask of Griselbrand* (the power of the creature that died), *Nissa's Revelation* (the card that was drawn meanwhile).
- **A spell with targets for each opponent or with a division cannot be cast** (601.2c, `illegal_target_decision`, known cause): *Mega Flare*, *Pollen Remedy*.
- **Two Phyrexian symbols, both paid with life** (107.4f): the player view finds no payment for *Solphim, Mayhem Dominus* and *Zopandrel, Hunger Dominus*.
- **"Whenever you win a coin flip" never triggers** (603.2): *Setzer, Wandering Gambler*, the same cause as *Chance Encounter* in W13.
- **One card each**: *Simian Sling* (603.2c: a blocked Sling that is a creature itself triggers twice), *Greenhouse // Rickety Gazebo* (613.1f: `characteristics` fault as soon as a land gets the ability), *Retreat to Coralhelm* (608.2d: "tap or untap" as a mode stops), *Mentor's Guidance* (707.10: the trigger that copies its own spell stops), *Gigantiform* (608.2d: the search cannot be declined), *Magmakin Artillerist* (514.3a: a trigger of the cleanup step waits until the next upkeep), *Eden, Seat of the Sanctum* (603.12: "another" leaves out only the source on the battlefield).
- **Only the player view stops, with `IncompleteKnowledge`**: *Demonic Embrace*, *Draugr's Helm*, *Dwarven Hammer*, *Leaf-Crowned Elder*, *Talent of the Telepath*, *Through the Breach*, *Kiora, Sovereign of the Deep*.
- **Grammar**: *Aid from the Cowl* (608.2c: a permanent card that stays in the library may go to the bottom too).

**For host A, no parked card**

- *Inscription of Abundance* (601.2b): an explicit "yes" to kicker is refused with several modes, a "no" is ignored.
- *Traumatic Revelation* and *Cecily, Haunted Mage*: a yes or no question is asked although nothing can be chosen or cast.
- *Wash Away* (601.2c): the AST reads "its owner's hand" as the hand of the caster.
- *Wolf-Skull Shaman*, *Kithkin Zephyrnaut*, *Mudbutton Clanger*: the AST asks for the creature type in the whole library, the cases behave as the top card only.
- Four more cases of *Setzer, Wandering Gambler* are in `B733/notes/removed` for the time after the repair.

**What the blind reader found.** The reader objected to 34 cards whose scripts had passed on both boundaries. 31 of them were changed and then confirmed by a reader: for example the die result of *Djinni Windseer* was in another row than the case said, and the graveyard of *Loathsome Chimera* could pay a cost that the case called unpayable. The other three were decided by hand: *Rockalanche* (the return of the land is reminder text), *Wash Away* (see above) and *Attentive Skywarden* (no battle card is admitted on this base, so its "or battle" is not shown).

**Checks of the whole wave.** The scans for menace, "one or more", crew, "in your graveyard", "under your control" and "each opponent" leave no required point open.

**Time and tokens.** 98 minutes from the first script to the last verdict, with five writers and two readers. About 13.0 million tokens for the agents: 8.3 million for writing and 4.7 million for reading.
