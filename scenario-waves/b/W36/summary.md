# Thirty-sixth wave of host B (W36)

27 December 2026 (UTC). Base: the preview branch with Landings 24 to 33 (`cdc3e63f953`), kit `B41`, tasks `B1123` to `B1138`.

This wave is no list of new cards. It is the third attack, on the 171 cards of W28 and W29 that were not attacked before: rulings, copies, a permanent that changes its controller, two replacement effects at once, objects that left, Adventures and split cards, three players and concessions. With it every card of W28 to W33 has been attacked once.

| | |
|---|---|
| Faults found | 14, each with its smallest case in `faults/` |
| Cases that pass and show something new | 285, on 154 cards (`more-cases.txt`) |
| Reader | 283 of 287 first answers agree |
| Read by the orchestrator | every case |
| Published pack | every case of W29 to W36 whose cards are in the pack of `main` ran with it too: two of W32 and W35 differ, none of W36 |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A transformed permanent has the mana value of its front face | 202.3b, 712.8e | wrong result | the same card with the front face up. The engine takes 0 for each permanent with its back face up (four cards tried), so every "mana value N or less" takes them. A copy of the back face does have 0 |
| 02 | The player who draws chooses which of two replacement effects applies first | 616.1, 614.11 | wrong result | Alhammarret's Archive with Notion Thief asks. With Words of War or Words of Wind the oldest "next time you would draw" always applies, also with two of them (ruling of 2004) |
| 03 | A card with flashback is cast from the graveyard for its mana cost by another permission | 601.2b, 702.34a | stops | a card without flashback; the flashback cost. The engine offers only the flashback cost |
| 04 | The Adventure of the top card of the library is cast | 715.3 | stops: `did not offer the declared mode choice` | the creature from the top; the Adventure from the hand. The same with The Belligerent, and from the graveyard with Yawgmoth's Agenda. Family of W34 number 2 and W35 number 6: no permission offers the Adventure |
| 05 | An Equipment target returns unattached when the creature target is illegal | 608.2b, 301.5c | stops: `invalid_resolution_effect` | an Aura as that target (it stays in the graveyard); a legal creature |
| 06 | A friend with two effects for the same counter chooses their order | 616.1e | stops: `no pending object choice` | "a counter on each creature you control" of Nissa asks. Family of W35 numbers 15 and 16. This file holds the answer already |
| 07 | The target of Vendilion Clique concedes while the controller chooses from that hand | 104.3a, 800.4a | player view only, stops: `IncompleteKnowledge` | a third player concedes. Only the player view stops |
| 08 | A spell cast with flashback is exiled when Neera's ability would put it into the library | 702.34a | wrong result | Remand, Memory Lapse and Counterspell exile it. Only the move "you may put it on the bottom ... If you do" misses the rule |
| 09 | An attack that costs a land and mana is paid with a chosen land | 508.1h, 508.1j | player view only, stops: `IncompleteKnowledge` | a chosen land without a tax; a tax with only one land. Only the player view stops |
| 10 | A creature with two instances of unleash may enter with two counters | 113.2c, 702.98a | stops: `no pending object choice` | one instance, printed or given by Tesak. The engine asks once. The form of the second answer is a guess |
| 11 | A player who left the game does not choose the blocks | 800.4a, 509.1a | wrong result | the creature of C blocks normally without the activation. In the fault nobody else can go on: a block or a pass of B or C is refused |
| 12 | After both players activated, each chooses for the creatures of the other | 509.1a | stops | one activation; the order B first, then A; three players as in the ruling of 2014-11-24 |
| 13 | Spider-Man 2099 may be cast in the turn of the opponent | 601.3, 102.1 | stops | the own first, second and third turn (refused) and the own fourth turn. "Your first, second, or third turns" says nothing about a turn of another player |
| 14 | The replaced first draw is completed before the second card is drawn | 614.11a, 121.6b | wrong result | one draw; dredge as the replacement of the first or of the second draw. The engine draws the first card and exiles the second |

**Number 1 is the most important one.** It needs no special card: every permanent with its back face up has mana value 0, so each "mana value N or less" takes it. **Number 14** is general too: a replacement of "the next time you would draw a card" runs after all the draws of the instruction.

**In older builds too:** 1, 3, 4, 5, 7 and 10 fail with the engine of Landing 23. The cards of the others are not in that build.

**Close to older numbers:** 4 to number 2 of W34 and number 6 of W35 (an Adventure that another permission offers), here for the top of the library and for the graveyard. 6 to number 16 of W35 (the order of two effects for the same counters is not asked). 7 and 9 are views of the player that cannot be built.

**Seen again, without a file of their own:** number 20 of W34 also for one sacrificed creature or artifact (a copy of Corpse Cobble, Beseech the Mirror); number 3 of W34 with Beseech the Mirror and Finality; number 17 of W35 with demonstrate on a face-down spell.

The cards are in the corpus already, so nothing is promoted by this wave.
