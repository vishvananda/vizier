# Forty-eighth wave of host B (W48)

27 December 2026 (UTC). Base: the preview branch with Landings 35 to 46 (`2565023590d`), kit `B51`, tasks `B1284` to `B1295`.

This wave is no list of new cards. It is an attack on 132 of the 351 cards that the list of alpha marks with `worker`: cards of the last landings that have only the cases of the worker who built them. The other 219 come next.

| | |
|---|---|
| Faults found | 5, each with its smallest case in `faults/` |
| Cases that pass and show something new | 174, on 123 cards (`more-cases.txt`) |
| Reader | 169 of 174 first answers agree |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | The opponent in a clash leaves the game while the other player decides about the revealed card, and that player still wins the clash | 800.4a, 701.30c, 701.30d | stops: `invalid_in_flight_cursor` | the player who is asked first leaves the game; a player who is not in the clash leaves. Sentry Oak stops too |
| 02 | The controller of Captivating Glance leaves the game while the opponent decides about the revealed card, and the game goes on | 800.4a, 701.30c | stops: `invalid_in_flight_cursor` | the same as number 1 |
| 03 | The opponent who is asked about the revealed card concedes in place of an answer | 104.3a, 800.4a | stops: `decision_pending` | a player who is asked for a vote, a number or a sacrifice may concede in place of an answer |
| 04 | A token copy of Whiplash Wordsmith enters prepared, and its controller casts the copy of its spell | 707.5, 722.3a | stops | a Clone of it; a token that a copied creature spell becomes (Double Major). Quasiduplicate fails too, and so does Skycoach Conductor with Cackling Counterpart |
| 05 | Sculpting Steel found by Jhoira enters as a copy of Assault Suit, and the life loss is four, the mana value of the permanent | 707.2, 202.3 | wrong result | a found artifact that copies nothing. As a copy of Ornithopter it costs three life too, and it must cost none |

**1, 2 and 3 are one family.** A clash asks two players one after the other. When one of the two leaves while the other one is asked, the game stops, and the asked opponent cannot concede at all. A bystander may leave, and so may the player who is asked first.

**4 belongs to the token copies of W46** (numbers 3, 5, 10, 11 and 12 there): the token lacks something that the card and a *Clone* have.

**5 is a fault of the reading of the text.** "That permanent" is read as the card that was found. The two differ only when the card enters as a copy of something.

**What passed.** In the kept cases the second card is *Cloudshift* or *Act of Treason* (10 cases each), *Doubling Season* (9), *Clone* (8), *Cackling Counterpart* (6), *Double Major* and *Furnace of Rath* (4 each), and all of these agree with the rules on both boundaries.

**One case is left out as doubtful.** *Goblin Game* takes a player who has cast *Angel's Grace* below zero, and then a *Shock* deals damage to this player. "Reduces it to 1 instead" has no clear answer when the total is below 1 already.

**Random ordinary combats (`scripts/scenario-kit/combat.py --extras`).** Two players, two turns, with refused attacks and blocks, creatures that change sides, and battles: seeds 1 to 2,500 on the engine of the new preview, no difference from the model on both boundaries. The runs with three players go on.

**Older cases on this base.** All landed cases of the corpus run again on the engine of the new preview, in packs of about 7,000 cards. This is not finished, so there is no result in this file.

The cards are in the corpus already, so nothing is promoted by this wave.
