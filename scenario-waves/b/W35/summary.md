# Thirty-fifth wave of host B (W35)

27 December 2026 (UTC). Base: the preview branch with Landings 24 to 33 (`cdc3e63f953`), kit `B40`, tasks `R031` to `R042` and `B1161`.

This wave is no list of new cards. It is the second attack, on the 125 cards of W32 and W33 and on 28 cards of W28: rulings, copies, a permanent that changes its controller, two replacement effects at once, objects that left, Adventures and split cards, three players and concessions.

| | |
|---|---|
| Faults found | 17, each with its smallest case in `faults/` |
| Cases that pass and show something new | 180, on 115 cards (`more-cases.txt`) |
| Reader | 177 of 180 first answers agree |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | The automatic payment leaves the Forest for the Giant Growth in the hand on both boundaries | 601.2h | player view only, stops | the native boundary; both boundaries when no card in the hand needs the Forest |
| 02 | The player who cast the Adventure of another player's card may cast the creature from exile | 715.3d | stops | an own card with an Adventure; the Adventure itself, cast through Talent of the Telepath. The other side of the fault: the owner may cast it |
| 03 | The turn goes on when the only defending player has left the game | 800.4a, 509.1 | stops: `priority_unavailable` | a second defending player (then only that player is asked); a concession before the attack |
| 04 | A card that is a target of both parts goes to the hand and the library is shuffled | 115.3, 701.24d | stops: `zone_change` | two different cards; one creature for two parts of Quandrix Command. **It was right up to Landing 23**: the likely cause is the commit "Shuffle the library of a target player with no card" |
| 05 | The right half of a split card is cast for its own mana cost less the reduction | 702.187b, 709.3a | wrong result | the same half from the hand; a card with one face |
| 06 | The Adventure of a card with mayhem is cast from the graveyard | 715.3, 702.187b | stops: `did not offer the declared mode choice` | the creature from the graveyard. Close to number 2 of W34, here with a permission for the graveyard |
| 07 | The controller chooses the order of compleated and Doubling Season: six or four loyalty counters | 616.1e, 702.150a | wrong result | all mana paid (eight); no Doubling Season (two). A right engine asks A here, so the case needs the answer as one more line then |
| 08 | Tokens that left before the trigger resolved are still copied | 608.2h, 707.2 | wrong result | the tokens are still there; another opponent concedes |
| 09 | A copy of a Room enters locked, and each of its doors can be unlocked | 709.5b, 709.5e | stops | the same door of the original. The copy offers only the door that the original has open |
| 10 | The new target of a copy must be a creature of the opponent who was chosen for the spell | 115.7, 707.10c | wrong result | another creature of the chosen opponent; the original spell |
| 11 | The other target is still exiled when the creature that would connive has left | 608.2b, 701.50b | stops: `invalid_resolution_effect` | both targets there; no card chosen and the creature gone. Under both readings of 701.50b the card is exiled |
| 12 | A player is still asked by the enters trigger of a creature that has left | 113.7a, 608.2h | player view only, stops: `IncompleteKnowledge` | the creature is still there. Only the player view stops, also after the creature died or was flickered |
| 13 | A copy of Dryad Arbor that is only an artifact has no green mana ability | 305.6, 707.9b | wrong result | a copy of a creature without a land type. The copy has no land type and no subtype, as it should |
| 14 | The controller chooses the order of two effects for a counter that is moved | 122.5, 616.1e | stops: `invalid_in_flight_cursor` | only one of the two effects. The engine asks here, and each answer stops it. Llanowar Reborn does the same |
| 15 | The controller chooses the order of two effects for the counters that a permanent enters with | 616.1e, 122.6a | wrong result | Captivating Cave asks, and both answers are right (five and six). Same family as number 7. A right engine asks A here |
| 16 | The controller chooses the order of two effects for the counters of a modal spell | 616.1e, 700.2 | wrong result | the two counters of Captivating Cave. A right engine asks A here |
| 17 | The ripple of a face-down spell may be declined | 702.60a, 708.4 | player view only, stops: `IncompleteKnowledge` | the face-down spell without Thrumming Stone. Only the player view stops |

**Probably one cause:** 7, 15 and 16 (the order of two effects for the same counters is not asked). 6 is close to number 2 of W34 (an Adventure that another permission offers). 12 and 17 are both a view of the player that cannot name the source of a question.

**Number 4 is a regression**: it was right in the builds up to Landing 23. In older builds too: 1, 2, 3, 5, 6, 8 to 13 and 17 fail with the engine of Landing 23; 7, 14, 15 and 16 could not be tried there.

**Number 3 is the most important one.** It needs no special card, only three players: after the concession of the only defending player nobody can take the next action. **Number 1** is the case of the question about the automatic payment (number 7 in the plan): the two boundaries pay with different lands, because only the native one looks at the cards in the hand.

The cards are in the corpus already, so nothing is promoted by this wave.
