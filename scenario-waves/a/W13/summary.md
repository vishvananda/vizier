# Thirteenth wave of host A (W13)

24 December 2026. Base `303910f7f3`, kit `K14`, tasks `A564` to `A623`.

| | |
|---|---|
| Cards | 720 new cards: 691 accepted, 29 parked (21 engine, 6 grammar, 1 lowering, 1 without a possible case) |
| Cases | 2,104, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 2,146 of 2,165 first answers agree. The other 19 are listed below |
| Audit by the lead | 29 accepted cards, 28 of them chosen at random, and 5 cards (18 cases) of the waves `W13` to `W16` of host B. The result was predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 57 cards, most of them because a fact was removed or changed after a run. Each one was derived again by hand |

**Parked cards.** The scripts are in `scenario-waves/a/parked/`. The largest group works natively and fails only in the player view.

- Player view, `IncompleteKnowledge` at the export while a choice is open: *Malfegor* (sacrifice of several creatures), *Velomachus Lorehold* (a spell among the seven cards), *The Hunger Tide Rises* (search after a sacrifice), *Iron Man, Titan of
  Innovation* (search after a Treasure token was sacrificed; a sacrificed card works).
- Player view, playing a land from exile (`InvalidAction`, 305.1): *Nightveil Specter*, *Evendo Brushrazer*.
- Player view, automatic payment: *Laquatus's Disdain* (target "from a graveyard"), *Drivnod, Carnage Dominus* (Phyrexian mana paid with life only).
- "End the turn" with more than seven cards in hand: the discard of the cleanup step cannot be answered (514.1, 724.1d): *Time Stop*, *Discontinuity*.
- A legal choice or a resolution stops the engine: *Ertai Resurrected* (counter an ability), *Untimely Malfunction* (new target for an ability, 115.7a), *Sinister Waltz* (return two at random), *Bone Harvest* (several cards on top of the library
  with a later draw), *Elminster's Simulacrum* ("for each opponent, up to one target", known), *Multiversal Passage* (the basic land type of a played land, 614.12a).
- Wrong result: *Chandra, Fire Artisan* (loyalty lost by damage does not trigger, 120.3c), *Sphinx's Decree* (no effect in the next turn, 101.2), *Heat Shimmer* (the token is never exiled), *White Orchid Phantom* (no search after the land is
  destroyed, 608.2h), *Flameblast Dragon* ("you may pay {X}{R}": natively 0 damage, 107.3f).
- Grammar: *Mishra's Command* ("discard up to X cards"), *Kindle the Carnage* (a random discard is not a payment), *Timely Reinforcements* ("fewer creatures than an opponent" with two opponents), *Dawnbreak Reclaimer* (an opponent without a
  creature card), *Blightwing Bandit* ("that player's library" is the wrong player), *Craig Boone, Novac Guard* ("deal that much damage to them" is the wrong player).
- Lowering: *Quest for the Nihil Stone* (the condition of the trigger has no program).
- No case possible: *Angrath's Fury* (the named card is not in the pack).

A fault was also seen that does not stop a case: after cards were conjured, automatic payment fails in the player view (*Toralf's Disciple* pays by hand).

**First answers that differ.** 14 of the 19 are the side of a coin, a die roll or a random card, which nobody can derive from the text. The others: the notation of an order (*Advice from the Fae*), the numbers of tokens (*Halsin*), a
turn that the reader counted wrong (*Ichorid*), a script with a second card that fits (*Broodcaller Scourge*, corrected), and *Lizard, Connors's Curse*: a noncreature artifact that "becomes a green Lizard creature" is no longer an
artifact (205.1a; the ruling for the same words on *Oko, Thief of Crowns* says so).

**Extended after a reading.** 80 cards came back from a reader because a printed part had no proof, or the lead found the gap. The most frequent gaps are now a list of eight points in the writer brief: the kind of a chosen or searched card, the kind
of a cost, a count of permanents with creatures only, "all" with one object, an amount that is the same in each case, "if you do", a condition that is never false, and a second limit that hides the first one.

**Known gaps in accepted cards**

- *Chandra's Firemaw*: the card *Chandra, Flame's Catalyst* is not in the pack. The search, the shuffle and the decline are shown, the found card is not.
- *The Princess Takes Flight*: the AST returns one card. More than one card needs a copied chapter ability, and no case shows it.
- The Backgrounds: no case has a commander of another owner.
- The hideaway cards: no case shows the number of cards that are looked at.
- A search for a kind of card is often shown with an unfit card first in the alphabet and a number as the answer. Host B found that the numbers of such a search do not always follow the alphabet, so some of these cases prove the kind less than they seem
  to. The sure form is a library in which no card fits. The facts of the cases are right.
- The end of many effects "until end of turn", the sorcery timing of some abilities and a declined choice are not shown for each card. The verdict of each card names them.

**Changes of the kit.** `scn check` refused each case in which a payment by hand is illegal at its commit (*Shanna, Purifying Blade*, *Mortarion, Daemon Primarch*). It is repaired with a test. Both briefs have new recipes.

**Time and tokens.** About 350 minutes of work from the first writer to the last verdict (a pause of 284 minutes is not counted), with at most three agents. About 15.8 million tokens for the agents: 10.3 million for the writers, 5.5 million for the readers.
