# Twenty-eighth wave of host B (W28)

26 December 2026 (UTC). Base: Landing 23 (`94a091a4990`), kit `B36`, tasks `R031`, `R032` and `B1123` to `B1126`.

| | |
|---|---|
| Cards | 71 accepted, 2 parked, of 73 |
| New cards of Landing 23 (`B1123` to `B1126`) | 44: 43 accepted, 1 parked |
| Own cards of the parked list (`R031`, `R032`) | 24: 23 accepted, 1 parked with another fault |
| Held cards of host A (`R032`) | 5, all accepted |
| Cases | 516 new ones, all pass on both boundaries |
| Reader | 508 of 516 first answers agree. The other eight: five coin flips that the reader had to guess, two passes that it overlooked, and the order of two entries of one mana pool |
| Read by the orchestrator | 20 random cards (seed 28): 20 right, 0 wrong, 0 empty. Also every changed case of the cards that it decided |
| Logged changes of facts after a run | 43, each with its rule |
| Cards decided by the orchestrator | 15, each with a written reason |

**Most returned cards were faults of our scripts, not of the engine.** Landing 23 repairs one of the 24 own cards (*Saltskitter*). For 22 others and for the 5 cards of host A the script was wrong: an answer or two passes were missing, the other player had to answer, the second copy is `choice 1`, a split of colors is named with the activation (`producing blue black`), or a card revealed as a cost is named as `sacrifice`. All parked cases that end with an unanswered question were looked through for this. The rule is in the guide of the writers now: "nothing is asked" is only proved by a trace. The last one, *Crucible of the Spirit Dragon*, had a wrong script too, and has a real fault behind it (below).

**Cards that leave the parked list:** *Assassin Gauntlet*, *Calciform Pools*, *Chance Encounter*, *Cloud Cover*, *Disciple of the Ring*, *Dreadship Reef*, *Fungal Reaches*, *Haruspex*, *Impulsive Maneuvers*, *Mechanical Mobster*, *Mega Flare*, *Molten Slagheap*, *Nalfeshnee*, *Petalmane Baku*, *Reidane, God of the Worthy*, *Saltcrusted Steppe*, *Saltskitter*, *Shivan Wumpus*, *The Theorist, Jace Beleren*, *Urza's Engine*, *Venser, Fervent Forger*, *Whispering Madness*, *Zndrsplt, Eye of Wisdom*. From the list of host A, whose files are not changed here: *Banefire*, *Dash Hopes*, *Machine God's Effigy*, *Setessan Tactics*, *Temporal Extortion*.

**Parked.**

| Card | What goes wrong | Kind |
|---|---|---|
| Thrumming Stone | ripple with two more copies among the four cards: the player view stops at the second free cast, as for the five *Surging* cards of W27 | engine, player view |
| Crucible of the Spirit Dragon | "Add X mana in any combination of colors": a mix of up to four mana works, and five or six mana of one color. Every mix of five or six is refused (`mana_source_unavailable`), also `red red red white white` | engine, both |

**Still open on Landing 23, although the notes call them a matter of the script.** With the answer lines of the notes the engine says that nothing is asked: *Adeline, Resplendent Cathar* (the planeswalker for the attacking token), *The Wandering Minstrel* (the order of two effects), *Nihilith* and *The Lord of Pain* (no trigger). They stay on the list and are tried again on the next landing.

***River's Grasp* has an exact fault now:** the engine puts the question for the card to the player who revealed the hand. The text says "you choose a nonland card from it". The parked rows say so.

**What the blind readers found.** They objected to five cards that had passed on both boundaries and the check of the tool, and named two weak cases of a sixth, *Blaster*:

- *Hezrou // Demonic Stench*: "blocked this turn" was only shown during combat. *Ride Down*: trample of the wrong attacker could not be seen, because its blocker was too large.
- *Blaster, Combat DJ*: a refusal "only as a sorcery" had no mana for the ability either, so it proved nothing; and a wrong trigger would have stayed on the stack unseen.
- *Assassin Gauntlet*: no object of the wrong kind was refused. *Reidane // Valkmira*: the own spell came when the shield was gone already.
- *Setessan Tactics*: the other creature in the fight dealt no damage, only green mana paid for the second target, only one target used the ability, and the refusal in the next turn met a tapped creature, so it had two reasons.

The orchestrator closed two more gaps after the reading:

- *Tesak, Judith's Hellhound*: a Dog with another counter and one without a counter were missing.
- *Impulsive Maneuvers*: nothing apart from the card showed who won the flip, and the reader could not know it. With *Zndrsplt, Eye of Wisdom* beside it, the drawn card shows it.

**The earlier waves on Landing 23.** W24 (3,732 cases), W26 (1,791) and W27 (403) ran again and all pass. Of W25 (3,955) only the nine old cases of *Sludge Titan* fail, which is known.

All other cards of the parked list ran again on Landing 23 and still fail, except five that pass but cannot show their main part or have no support record (*Imperial Mask*, *Lens of Clarity*, *Pious Kitsune*, *Patchplate Resolute*, *Teferi's Contingency*). 149 cards are on the list now.
