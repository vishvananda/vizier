# Forty-third wave of host B (W43)

27 December 2026 (UTC). Base: the preview branch with Landings 30 to 40 (`83057101cee`), kit `B47`, tasks `B1234` to `B1245`.

This wave is no list of new cards. It is an attack on 132 landed cards that no attack has seen, in the same way as W41 and W42. Beside it, landed cases ran in a changed form whose result must stay the same, and the sweep over all landed permanents went on.

| | |
|---|---|
| Faults found | 20, each with its smallest case in `faults/` |
| Cases that pass and show something new | 190, on 129 cards (`more-cases.txt`) |
| Reader | 187 of 191 first answers agree |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Reckless Imp on top of the library is cast for its dash cost with Future Sight and attacks at once | 118.9, 702.109a | stops: `did not offer the declared mode choice` | the same cast from the hand; the cast from the top for the mana cost; blitz, impending, cleave, overload, awaken and kicker from the top. The way is not offered (`did not offer the declared mode choice`). The same fault in each case that was tried with evoke, emerge and bestow, and from the graveyard with Karador, Ghost Chieftain, there with blitz too. The rulings for Magus of the Will and Forgotten Cellar say that alternative costs may be paid. Mutate and Adventure (W40 4) belong to the same family |
| 02 | Mulldrifter on top of the library is cast for its mana cost with Future Sight | 601.2a, 601.3 | stops: `did not offer the declared mode choice` | cards with dash, bestow, mutate, blitz, impending, kicker, cleave and overload from the top; Mulldrifter from the hand, with the same line. A card with **evoke, offspring or casualty** cannot be cast at all from the top of the library or from the graveyard, neither for its mana cost nor with the other cost, in each form of the script (`did not offer the declared mode choice`, and `not_in_hand` without a mode). Seen with Future Sight, Experimental Frenzy, Vizier of the Menagerie, Karador, Lurrus, Serra Paragon, Kess and Yawgmoth's Will, and with Mournwhelk, Coruscation Mage and Illicit Shipment |
| 03 | Dread Fugue is cast from the graveyard with Kess for its cleave cost and is exiled | 614.1a, 118.9 | wrong result | the same cast for the mana cost; the overload cost under Yawgmoth's Will. With an alternative cost (cleave, overload, awaken) the spell goes to the graveyard, where it can be cast again in the next turn |
| 04 | Willbender on top of the library is cast face down with Future Sight | 702.37a, 702.37c | stops | the same line with the card in the hand. The engine answers `unknown_ability`; the same from the graveyard with Karador |
| 05 | Echoing Truth returns a commander, and its owner puts it into the command zone | 903.9b | stops: `no pending object choice` | Unsummon, Evacuation, Upheaval, Devastation Tide, Whelming Wave, Crush of Tentacles and Time Wipe ask the owner. The same fault with Consuming Tide, Terminus and Hallowed Burial: nobody is asked |
| 06 | B, who controlled the enchanted creature, has lost the game, so Traveling Plague stays in the graveyard | 800.4b | wrong result | a controller who is still in the game. The engine asks B, who has left, and the Aura returns under the control of B. The same after a concession |
| 07 | B sacrificed Seal of Fire, and A chooses it as the source for Haazda Shield Mate | 609.7a | refused | Prodigal Sorcerer on the battlefield. The same fault with a Prodigal Sorcerer that was destroyed with its ability on the stack: only permanents and spells can be chosen |
| 08 | Shock, Eye for an Eye and Furnace of Rath: each player loses 4 life in each order | 614.5, 616.1 | wrong result | the other order; two Eyes for an Eye without the Furnace. Here the Furnace comes first, and the damage of the Eye is then doubled again: 8 for B |
| 09 | Rebirth sets the life total of A from 10 to 20, and Rhox Faithmender doubles the life gained | 119.5, 614.1a | wrong result | Resolute Archangel in the same place gives 30; Platinum Emperion stops Rebirth |
| 10 | Under Maralen of the Mornsong a player cannot choose to draw two cards with Truce | 121.3 | wrong result | the answer 0. No card is drawn, but the choice is accepted. The same fault with "you may draw a card" (Oculus) |
| 11 | Holo-Engineer changes the token of myriad, which is still attacking the third player | 614.1a, 702.116a | wrong result | the token of myriad without Holo-Engineer; "tapped" and "exile it at end of combat" are kept. The same fault with Divine Visitation. The rulings of both cards say that "attacking" still applies |
| 12 | Holo-Engineer changes the Army token of amass, so nothing gets the counter | 701.47a | wrong result | amass without Holo-Engineer. The engine puts the counter on the Illusion. The same fault with Divine Visitation |
| 13 | B attacks A and concedes, and A declares no blocks | 800.4j, 509.1 | stops | the same without the concession. After the passes the declare blockers step begins and nothing can go on: a pass is refused, and the block stops the engine with `declared combat has no active player`. Close to number 1 of W40, but here no spell is cast |
| 14 | A Clone of Grizzly Bears is turned face down by Ixidron, and the game goes on for each player | 708.2a, 707.2 | player view only, stops: `IncompleteKnowledge` | the engine itself; Grizzly Bears that are no copy, also under Turn to Frog. The view of the other player stops with `IncompleteKnowledge` for each copy that is face down: Clone, Spark Double, and Mirage Mirror as a copy of Wall of Deceit |
| 15 | Worf attacks B, B loses to Shock while the ability waits, and one card is still exiled | 800.4i | wrong result | all of these with an opponent who stays, and melee (Wings of the Guard), which counts the one who left. **Each effect that counts what opponents did this turn forgets a player who has left**: battlefront (Worf, Korok, Rite of Ascension, Own the Day costs {1} too much; ruling of 7 October 2026), Militant Angel makes no Knight, Teysa, Opulent Oligarch makes no Clue and Tymna the Weaver has X = 0 (their rulings say that such a player is counted) |
| 16 | Cautious Survivor does not trigger again in the third main phase of the turn | 505.1b | wrong result | the second main phase after Relentless Assault. Rootwise Survivor does the same: "your second main phase" is true for each main phase after a combat |
| 17 | A game with three players, and A casts Steady Progress and proliferates one creature | 701.34a | player view only, stops | the engine itself; two players. **Each proliferate in a game with three players stops the player view** (`InvalidId`, `graph.pending_proliferate`), also when nothing has a counter. No landed case has proliferate and three players. Found by the sweep (Patrolling Peacemaker) |
| 18 | A token copy of Glitch Interpreter returns to the hand and is gone, and A manifests dread | 701.62a, 111.7 | player view only, stops: `IncompleteKnowledge` | the engine itself; the card Glitch Interpreter, also when it has left in response. The view stops with `IncompleteKnowledge` at the choice between the two cards when the source was a token and is gone. Found by the sweep |
| 19 | A Clone of Archetype of Finality still takes deathtouch from Typhoid Rats after the Archetype has died | 707.2, 613.1f | wrong result | the same with the original still there; two Archetype cards of which one dies. "Creatures your opponents control lose … and can't have or gain …" of a copy ends when the copied card leaves the battlefield. The same with a token copy and with Archetype of Imagination. Found with landed cases in the form of a Mirage Mirror |
| 20 | A Clone of Wall of Deceit is turned face down and then face up for the morph cost of the Wall | 702.37e, 707.2 | stops | the Wall itself. The engine answers `unknown_ability`; the same with Mischievous Quanar and with a Clone of Willbender under Ixidron. The player view stops already when the copy is turned face down |

**The most serious ones:**

- **17: proliferate in a game with three players** stops the player view, each time and with each card. No landed case has both.
- **2, 1, 4 and 3: cards that are cast from the library or the graveyard.** A card with evoke, offspring or casualty cannot be cast from there at all, not even for its mana cost (67 landed cards). Dash, emerge and bestow are not offered from the library, blitz is not offered from the graveyard, and a card with morph cannot be cast face down. A spell that Kess casts for another cost than its mana cost is not exiled.
- **14, 19 and 20: permanents that are copies.** A copy that is turned face down stops the view of the other player and cannot be turned up again. A copy of an Archetype stops to work when the original leaves the battlefield.
- **15: a player who has left the game is forgotten by each effect that counts what opponents did this turn** (800.4i): battlefront, *Militant Angel*, *Tymna the Weaver*, *Teysa, Opulent Oligarch*. Melee is right.

**The game stops:** 13 (the attacking player concedes before blockers are declared); only for the player view 14, 17 and 18.

**Near an older number:** 13 is near W40 number 1, with another player who leaves and another step. 11 and 12 are one family: *Divine Visitation* and *Holo-Engineer* change the token, and the engine then forgets what the effect does with it. 5: some effects ask for the command zone and some do not.

**Seen again, without a file of their own:**

- *Bumi, King of Three Trials* enters with no Lesson card in the graveyard: the player view stops at a mode question with the maximum zero, W38 number 3. It is the plain case of that card.
- An Adventure card of another player that *Heartless Conscription* or *Mnemonic Betrayal* lets you cast: W35 number 2.

**Changed forms of landed cases.** Each run takes landed cases, changes one thing that may not change the result, and compares. Done, and without a fault: the players A and B exchanged (2,040 cases), each permanent owned by the other player (1,457), each instant or sorcery copied by *Twincast* while the original is countered (4,645). Done with three faults: a *Mirage Mirror* that is a copy of the card takes its place (24,162 cases). Samples with four faults: cards cast from the top of the library, from the graveyard and with *Omniscience*. The full runs of these follow, and landed cases with a silent third player.

**The sweep without facts** (`scripts/scenario-kit/sweep.py`): two of four quarters of the landed permanents are done (9,497 cards). Numbers 17 and 18 come from it. Left out, because their text names cards that are not in the pack: *Oracle of the Alpha*, *Sanguine Brushstroke*, *Nivea, Beloved Battlemage*.

The cards are in the corpus already, so nothing is promoted by this wave.
