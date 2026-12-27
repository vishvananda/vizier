# Fifty-first wave of host B (W51)

27 December 2026 (UTC). Base: the preview branch with Landings 35 to 46 (`2565023590d`), kit `B52`.

This wave is no list of cards. It asks one thing: what happens when a player concedes while a question is open? Rule 104.3a says that a player can concede at any time.

| | |
|---|---|
| Faults found | 16 files in `faults/`, each the smallest case. 1 to 3 are repaired by host A since my note of 17:48 UTC |
| Questions asked | the first question of 24,616 landed cases, on five packs |
| Random games of four turns | 800 games of two players without a difference; 500 of three players without a new fault |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. For each file but 11 and 13 the same game was also run with the concession at another moment, before the question or after the answer, and there it is right.

| No | What must happen | Rules | The engine now |
|---|---|---|---|
| 01 | A player leaves at the scry of Opt, and later a Shock of another player resolves | 800.4a | **stops**: `event_apply`, and so does each later spell of the game |
| 02 | The same with the Shock under Opt | 800.4a | **stops**: `event_apply` |
| 03 | A player leaves at the question of Reef Shaman, and another player pays with a Mountain | 800.4a | player view only: `IncompleteKnowledge` |
| 04 | Another player leaves at the question of Daring Discovery, and the card still goes to the hand | 701.57a | **wrong result: the question is gone**, and the card stays in exile |
| 05 | Another player leaves while Marrow Chomper asks what it devours | 702.82a | **stops**: `ability_definition` |
| 06 | Another player leaves while Stormrider Rig asks whether it moves to a new creature | 603.5 | **stops**: `event_apply` |
| 07 | Another player leaves while the miracle of Vanishment is offered | 702.94a | **stops**: `invalid_in_flight_cursor` |
| 08 | Another player leaves while Aven Fisher asks whether a card is drawn | 603.5 | player view only, stops: `InconsistentFact("decision.continuation")` |
| 09 | The player with the initiative leaves at the question for the dungeon, and the next player takes the initiative | 726.4 | **stops**: `event_apply` |
| 10 | The controller of Miasmic Mummy leaves when each player discards | 800.4a | **stops**: `invalid_in_flight_choices` |
| 11 | The target of Run Afoul leaves when asked for the sacrifice, and the spell finishes | 800.4a | **stops**: `invalid_in_flight_cursor` |
| 12 | A player leaves when the emblem of Koth asks for a target | 800.4a | player view only, stops: `InvalidObservation` |
| 13 | The target of Skullscorch leaves when asked for the 4 damage, and the spell finishes | 800.4a | **stops**: `draw_player` |
| 14 | Another player leaves while Sylvan Library asks whether two more cards are drawn | 603.5 | **stops**: `program_evaluation` |
| 15 | A player concedes when Mind Rot asks for the discards | 104.3a | refused: `decision_pending` |
| 16 | A player concedes while another one chooses to tap or untap a creature | 104.3a | refused: `decision_pending` |

## Which questions are left

**A. Another player leaves.** The third player owns nothing, so every fact of the case must stay. 19,591 of 23,895 cases are right.

| Question of | Result | Cards | File |
|---|---|---|---|
| discover | the question is lost | 12: *Daring Discovery*, *Contest of Claws*, *Quintorius Kand*, *Chimil*, *Long-Range Sensor*, *Brass's Tunnel-Grinder*, *Zoyowa's Justice*, *Ashaya's Enduring Bond*, *Franklin Richards*, *U.S.S. Discovery*, *Curator of Sun's Creation*, *Monstrous Vortex* | 04 |
| "as this enters": devour, amplify, tribute, exile or sacrifice something | `ability_definition` | 33 | 05 |
| "you may attach this" | `event_apply` | 11 | 06 |
| miracle; a choice that several players make in a row (*Words of Wind*, *Indentured Djinn*) | `invalid_in_flight_cursor` | 13 | 07 |
| *Sylvan Library*, *Grenzo's Rebuttal* | `program_evaluation` | 2 | 14 |
| "you may draw", "you may copy that spell" of a triggered ability | the view stops | 74 | 08 |
| modes of a triggered ability; tap or untap; the order of damage replacements; "choose a color, a type, a number" as it enters; new targets of a copy; "you may search"; exert; a text word | refused | about 1,900 | 16 |

**B. The asked player leaves.**

| Question of | Result | Cards | File |
|---|---|---|---|
| their own resolving spell or ability | accepted, and the next spell stops the game | nearly all | 01, 02, 03 |
| the initiative, for a dungeon | `event_apply` | 19 | 09 |
| "each player discards", its controller | `invalid_in_flight_choices` | 13 | 10 |
| "target player sacrifices" with a condition, *Head Games*, some Commands | `invalid_in_flight_cursor` | 25 | 11 |
| an emblem, or a copied ability, for a target | the view stops | 29 | 12 |
| *Skullscorch*; *Minion of Leshrac* (`unsupported_trigger_effect`) | stops | 2 | 13 |
| "target player discards"; an object that an opponent's spell wants; tap or untap; damage replacements | refused | about 560 | 15 |

After the repair of 1 the other rows of B can look different, because the survey only passed priority after the concession. A new version of it (a *Shock* after each accepted concession) is ready for the next preview.

**No fault:** in cases with three players a question often goes away when a player leaves. In 115 of 136 the source or the answer belonged to the player who left. I read the other 21: that player was the only other choice (*Nemesis Phoenix*, myriad), or the cards to choose from were theirs.

**Limits of the script runner, no faults of the engine.** A script that ends with `C block [];` in a turn whose active player has left stops with "declared combat has no active player"; one more pass helps. After a concession a "you may pay ... When you do" ability wants its payment line first.

## Beside the concessions

**An unused *Words of Worship* beside landed cases** (`changed.py --form idle`), four of five packs: 62,421 cases, 144 differences that a harmless enchantment does not make. They are the fault of W50 3 to 8, which host A has repaired. The effects behind them are: search a library for a card and put it into the hand or, with some cards, onto the battlefield (*Three Visits*, *Demonic Tutor*, *Reclaim the Wastes*); look at the top cards and put them back in any order (*Index*, *Sage Owl*); change a target (*Meddle*, *Reroute*, *Imp's Mischief*); counter "unless its controller pays" with a second amount (*Lofty Denial*, *We Say Thee Nay!*, *Bring the Ending*); exploit; "that creature's controller gains life / creates a token" (*Solitude*, *Captain Marvel*, *Cavalier of Dawn*, *Amphin Mutineer*, *Cityscape Leveler*); "you may" with a loot or a sacrifice (*Baral*, *Angelic Renewal*); *Excava* (`program_evaluation`). I will run the form again on the next preview.

**A question, no fault file.** B gains control of a creature of A with *Act of Treason*, *Turn Against* or *Grab the Reins* and concedes in the turn of A. A has the creature again, but the haste is gone too, so it cannot attack. 800.4a ends "any effects which give that player control", and its example speaks of the "change-of-control effect" of *Act of Treason*. The example of 613.6 calls the whole text one effect. I do not know which reading is right.
