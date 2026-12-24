# Fifteenth wave of host A (W15)

24 December 2026. Base `81a9cb31ff`, kit `K15`, tasks `A684` to `A735`. The wave ends here because the scenario work pauses. The tasks `A736` to `A743` of the same cut are not started and stay open.

| | |
|---|---|
| Cards | 624 new cards: 587 accepted, 37 parked (30 engine, 4 grammar, 2 lowering, 1 harness) |
| Cases | 2,165, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 2,188 first answers, 15 of them differ. They are listed below |
| Audit by the lead | 20 cards chosen at random (18 accepted, 2 parked), every value derived again by hand, and 5 cards (20 cases) of the wave `W21` of host B. The results of host B were predicted before the `.check` was opened. No wrong expected fact. The state of every parked case was read once more |
| Lead decisions | 35 cards, most of them because a fact was removed or changed after a run. Each one was derived again by hand |

**Parked cards.** The scripts are in `scenario-waves/a/parked/`.

- Player view, `IncompleteKnowledge` at the export; the native side passes (10 cards, the largest group). While a choice is open: *Forbidden Ritual*, *Knowledge Exploitation*, *Treasure Keeper*, *Auriok Survivors*. With a copy on the battlefield: *Mythos of
  Illuna*, *Nascent Metamorph*. With an ability or a spell on the stack: *Hate Mirage*, *Wickerfolk Indomitable*, *Scourge of Nel Toth* (the last two are cast from the graveyard with a sacrifice). At an automatic payment: *Gideon's Intervention*
  (after damage that is not prevented; a payment by hand passes; the same message as *Angel of Condemnation*).
- Player view, `InconsistentFact` (`offer.library_source`) when players play with the top card revealed: *Field of Dreams*, *Wizened Snitches*.
- Player view, an alternative cost with X (`InvalidAction`, 118.9): *Disrupting Shoal*. The cause is now known, and it is the same for *Sickening Shoal* and *Nourishing Shoal*: the player view allows the alternative cost only if the printed mana cost could
  be paid too.
- Mana that stays "until end of turn" never goes away (514.2, 500.5): *Tundra Fumarole*, *Rousing Refrain*, and *Kessig Naturalist* of `W14`.
- `event_apply`: *Afterlife from the Loam* (one target in each of two graveyards), *Akki Battle Squad* (a modified creature attacks), *Minion Reflector* (a token copy with its own "dies" ability is sacrificed).
- `invalid_resolution_effect`: *Foreshadow* (the name is chosen), *Return the Favor* (each mode).
- `characteristics`: *Tolarian Entrancer* (the delayed change of control resolves at end of combat).
- A legal action is refused: *Banefire* (Counterspell cannot target it, 115.1a), *Tempted by the Oriq* ("for each opponent, up to one target", 601.2c), *Mishra, Tamer of Mak Fawa* (the granted ward cost "sacrifice a permanent" cannot be paid, 702.21a),
  *Melek, Reforged Researcher* (no reduction for the first spell in the next turn, 601.2f).
- Wrong result: *Terrific Team-Up* (the damage does not count the +1/+0 of the same spell, 608.2c), *Soulfire Eruption* (no effect when a player is the first target, 608.2f), *Torrent of Souls* (the returned creature gets no bonus, 611.2c),
  *Torch the Tower* (with bargain the killed permanent is not exiled, 614.1a), *Biogenic Upgrade* (the counters are not doubled, 608.2c).
- Grammar, one group with the syntax tree `FirstWilling(All)` for "any player may ..." (101.4): *Dash Hopes*, *Book Burning*, and *Temporal Extortion* of `W14`. After one player has accepted, the other players must still get the option (rulings of 2007-02-01).
  Three accepted cases need one more answer when the tree is repaired: `set.JUD.browbeat-caster`, `set.JUD.breaking-point-self` and `foundation.player_loops2.browbeat_first_player`. *Rhystic Scrying*, *Rhystic Tutor* and *Wild Might* have the same tree and stay
  accepted; their rulings (2004-10-04) point the same way. Later cards with the same words: *Phantasmagorian* (`A743`), *Brain Gorgers* (`A756`), *Shivan Wumpus* (`A774`).
- Grammar: *Misinformation* (the caster orders the cards, 608.2d), *Brave the Wilds* (a target is demanded without bargain, 702.166d).
- Lowering: *Fight with Fire* (the kicked spell with a division is refused, 601.2d), *Phyrexian Revoker* (the ability of a card in the hand is not forbidden, 602.5).
- Harness: *Lens of Clarity* (it only lets a player look at hidden cards, so no fact changes).

Faults that do not stop a case: exert at the turn change gives `event_apply` when the same player has two turns in a row (*Ahn-Crop Crasher*, as *Bitterblade Warrior* before); with a turn of the opponent in between it works.

**First answers that differ.** None of them was a wrong expectation. An error of the reader, who then agreed: *Kheru Lich Lord* (the attacker flies), *Druid of Purification* ("you" is the controller for every chooser), *Gahiji, Honored One* (which creature attacks the
planeswalker), *Whirlpool Whelm*, *Grimdancer* and *Dack's Duplicate* (the number of an option). The meaning of a line of the script, which the text does not give: *Experimental Augury* (which card stays higher), *Avenger of the
Fallen* and *Elturel Survivors* (the step in which the script ends; both scripts are clearer now). A fact that was added later: *Pirated Copy*, *Brothers Yamazaki*.

**Extended after a reading.** 28 cards came back from a reader because a printed part had no proof. The lead added more cases after its own look, most of them a refused target of the wrong kind, a refused card in the other graveyard, or "target opponent" with the caster itself.

**Two cards were parked without a fault** and are accepted now: *Borderland Explorer* (the hand of B belonged to A in the state) and *Martyr's Bond* (two passes too many before the answer). The writer brief names the sign of each error.

**Known gaps in accepted cards**

- *Down for Repairs*: the effect on an Attraction (no such card in the pack). *Imperial Recruiter*: the word "creature" (no other card with power 2 or less). *Nahiri's Warcrafting*: "or battle".
- *Marvin, Murderous Mimic*: "don't have the same name". *Fallaji Wayfarer*: the sentence about color identity. *Port Inspector*, *Vizier of the Menagerie*, *Mikey & Don*: looking at hidden cards changes no fact.
- `W14`: *Filigree Racer*, *Profane Command*, *Inscription of Ruin*, *He Who Hungers* have no refused case for a card in the other graveyard.
- The verdict of each card names the limits that no case shows, for example the end of an effect or a cast of the opponent.

**Changes of the kit.** Both briefs have new recipes, among them: the answer to a trigger that resolves in the automatic run of a spell, a search with a limit, splice, the order of cards on top of a library, and numbers of abilities that a permanent borrows.

**Time and tokens.** About 170 minutes from the first writer to the last verdict, with at most three agents.
