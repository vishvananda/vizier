# Eighth wave of host A (W08)

23 December 2026. Base `9021ca1320`, kit `K08`, tasks `A311` to `A370`. All finished checks were carried over to the kit `K09`; two cards got one more case with it.

| | |
|---|---|
| Cards | 720: 711 accepted, 9 parked (8 for the engine, 1 for the script runner) |
| Cases | 1,170, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 1,178 of 1,184 first answers agree. Two differences are errors of the reader (Patriot, Cabal Stronghold), two are a coin (Skyclaw Thrash), one is a land that need not be tapped (Renowned Weaponsmith), one was right and led to a parked case (Traveling Botanist) |
| Audit by the lead | 21 accepted cards, chosen at random, and 5 more cards of W06 of host B, because W07 of host B was not on its branch yet. The result was predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 32 cards, most of them because a fact was removed or changed after a run. Each one was derived again by hand |

**Parked for the engine, confirmed by hand.** The scripts are in `scenario-waves/a/parked/`.

- **An extra question** (608.2c), the largest group with three cards: *Risen Reef*, *Traveling Botanist*, *Archghoul of Thraben*. "Look at the top card. If it's a land card, you may ...": the
  engine offers the choice also for a card of another kind. The smallest script is `risen-reef-nonland`, one cast. *Rulik Mons* (W06, accepted) answers the same extra question in
  `rulik-mons-warren-chief-nonland`: when the engine is repaired, the last line of that script must go.
- *Skeleton Shard*, *Heartwood Shard* (602.2b): the cost "{3}, {T} or {B}, {T}" becomes one hybrid symbol, and an activated ability pays only its colored half. {3} is refused with `cannot_pay`.
- *Sparkspitter* (603.2): the token *Spark Elemental* is not sacrificed at the beginning of the end step.
- *Jack-o'-Lantern* (605.1a, 113.6b): the mana ability that works in the graveyard is refused with `mana_source_unavailable`.
- *Deathgorge Scavenger* (608.2c): the player declines the exile, but "if a creature card is exiled this way" still gives 2 life.

**Parked for the script runner.** *Savra, Queen of the Golgari*: after A has paid the life, the runner loses the question to B. It is the group of W07, and its repair is on the landing branch.

**Extended after the first reading.** These cards had right facts, but a printed part without a proof. They got a further or a stricter case, and a new reader predicted it: Dragonbroods' Relic,
Brotherhood Headquarters, Pious Warrior, Gwenna, The Mana Rig, Glaring Fleshraker, Momir Vig, Minas Tirith, The Great Mound, Projektor Inspector, Maelstrom of the Spirit Dragon.

**Known gaps in accepted cards**

- A helper card does not compile or is not in the kit: *Forge of Heroes* (a planeswalker commander; the runner takes only legendary creatures), *Bilbo, Unexpected Adventurer* (a battle), *Maelstrom of
  the Spirit Dragon* (an Omen card), *Dragonstorm Forecaster* (Dragonstorm Globe), *Renowned Weaponsmith* (Heart-Piercer Bow), *Brotherhood Headquarters* (a spell with freerunning).
- One limit is not shown: *Repurposing Bay* (one mana value only), *Forced Fruition* (A casts nothing), *Binding Mummy* and *Veil of Assimilation* ("you control"), *On the Trail* ("land card", the declined
  choice), *Shackle Slinger* ("an opponent controls"), *Ayesha Tanaka* (a mana value above her power), *Zhang Liao* (damage outside combat), *Projektor Inspector* (a Detective of B turned face up).
- *Rufus Shinra* and *Skyclave Shadowcat* have weak cases: only the missing choice shows the legendary token, and each creature has one counter.

**Changes of the tool and the briefs**

- From kit `K09`: controls for `{T}` in a cost and for the event of a trigger. From kit `K10`: no control for "another" behind "this creature or another", a clear message for a card that the kit
  lacks, and helper cards for a state that a card asks for ("suspected", "freerunning").
- A number in a choice follows the alphabet of the alias names in the script, not the order in the state. Both briefs said something else.
- The briefs have one recipe for an optional payment, the order of mana "in any combination", and the way to pay for a foretell action.

**Time and tokens.** 81 minutes from the first writer to the last verdict, with six writers and two or three readers; the last six minutes are the two cards that waited for `K09`. About 10.1 million
tokens for the agents: 7.1 million for the writers with the reworked cards, 3.0 million for the readers.
