# Thirty-seventh wave of host B (W37)

27 December 2026 (UTC). Base: the preview branch with Landings 24 to 33 (`cdc3e63f953`), kit `B42`, tasks `B1162` to `B1172`.

This wave is no list of new cards. It is the fourth attack, on 121 cards of W01 to W27 with the most rules in their text: cards that cast from other zones, change counters, tokens or damage, or have two faces. The questions are the same: rulings, copies, a permanent that changes its controller, two replacement effects at once, objects that left, and three players.

| | |
|---|---|
| Faults found | 18, each with its smallest case in `faults/` |
| Cases that pass and show something new | 202, on 99 cards (`more-cases.txt`) |
| Reader | 201 of 202 first answers agree |
| Read by the orchestrator | every case |
| Published pack | all cases of these 121 cards, old and new, ran with the pack of `main` too: none differs |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Two draws with a used Words of Waste and Asmodeus are both replaced | 616.1, 614.11a | stops | Words of Waste alone; Asmodeus alone; one draw with both (no question, W36 number 2). The engine asks for an order of two triggers although nothing triggered, and each answer ends the process. The same with Words of Wind |
| 02 | A Clone that becomes a creature with riot chooses its counter | 707.5, 614.12, 702.136a | stops: `invalid_in_flight_choices` | a token copy of the same creature. Also under Uncivil Unrest with any creature copied, with nothing copied, and with Spark Double |
| 03 | Six cards exiled for one cost leave the graveyard at the same time and trigger once | 603.2c, 601.2h | stops | delve; a discard of two cards as a cost; the same cards exiled by Tormod's Crypt. Wrong for each cost "exile N cards from your graveyard" and "sacrifice N creatures" |
| 04 | A spell cast while an ability resolves may be kicked | 702.33a, 601.2b, 608.2g | stops: `no pending object choice` | the same card kicked from the hand; the cast without the kicker. A mandatory additional cost is asked. Because no mana is due, the payment is skipped, and with it the question. The same with buyback, and with cascade |
| 05 | A spell whose kicker changes the search may be cast while an ability resolves | 601.2b, 608.2g | stops | Burst Lightning with Dreadhorde Arcanist; the same search spells with cascade (there the mode is asked). "You may cast target card" does not offer Vastwood Surge and Reclaim the Wastes |
| 06 | A spell cast from the graveyard with Kess and countered by Memory Lapse goes to the library | 614.15, 616.1a | wrong result | the same with Magus of the Will; Memory Lapse on a spell from the hand. Wrong with Kess, Maestros Ascendancy and Torrential Gearhulk |
| 07 | A spell with paid buyback that Kess lets a player cast can return to the hand | 616.1, 702.27a | wrong result | the same with Magus of the Will. The controller has the choice, so a repair may ask here. The same with Sins of the Past |
| 08 | A card in the graveyard can be cast with one of two unused permissions of one cast each turn | 601.2b, 601.3 | stops | one of them used already; Kess with Magus of the Will. The engine calls two limited permissions ambiguous and offers nothing (graveyard_spell_permission.rs) |
| 09 | The half without aftermath is cast from the graveyard by another permission | 709.3, 702.127a | stops | that half from the hand and from exile; a half of another split card from the graveyard. The same with Magus of the Will |
| 10 | A cast with aftermath leaves the permission of Kess unused | 702.127a, 601.2a | stops | a cast with flashback leaves it unused |
| 11 | A card cast from exile may be cast for its mutate cost | 702.140a, 601.2b | stops: `did not offer the declared mode choice` | mutate from the hand; the normal cast from exile. The same from the graveyard with Magus of the Will |
| 12 | Mowu enters with one more counter by its own effect | 614.12 | wrong result | counters put on Mowu later. An effect for a whole group (Kami of Whispered Hopes) is rightly not applied to its own source. Ruling of 2019-05-03 |
| 13 | The player who creates a token chooses which of two effects applies first | 616.1 | wrong result | two of the same card. Worldwalker Helm always applies before Adrix and Nev, and before Doubling Season |
| 14 | The controller of a permanent chooses the order when one effect changes the counters that this player would put | 616.1 | stops: `no pending object choice` | two effects that say "would be put". The same with Lt. Cmdr. Geordi La Forge and Optimization Annex. Family of W35 number 15 |
| 15 | The order of two counter effects is chosen for a counter from proliferate | 616.1, 701.34a | stops: `no pending object choice` | the same two effects on a plain ability. The same with amass. Family of W35 number 15 and W36 number 6 |
| 16 | The copy of a permanent spell cast for its warp cost is exiled at the end step | 707.10, 702.185a | wrong result | the card itself is exiled |
| 17 | The blue half with aftermath does not cost less by an effect for black spells | 709.3b, 601.2f | wrong result | the red half of a split card from the hand. With the permission of aftermath the engine takes the colors of the whole card |
| 18 | A spell with an optional sacrifice of any number of creatures is cast when no mana is due | 601.2f, 118.9 | player view only, stops | the same spell for mana; a fixed sacrifice without mana. Only the player view stops. The same with Xander's Pact and Spelljack |

**Number 1 ends the process** (`game/command.rs:451`, "yielded command owns work"), also in a game. **Number 3 is the most general one:** each cost "exile N cards from your graveyard" or "sacrifice N creatures" moves its cards one after the other, so each "whenever one or more" triggers N times. Number 4 is general too: no kicker and no buyback for a spell that is cast while something resolves.

**In older builds too:** 1, 8 and 11 fail with the engine of Landing 23. The cards of the others are not in that build.

**Close to older numbers:** 13 to 15 to the numbers 7 and 14 to 16 of W35 and 6 of W36 (the order of two effects). 6 and 7 are one question: which effect says where a spell goes when Kess or a card like her would exile it.

**Seen again, without a file of their own:** Jaya Ballard's emblem and a card with flashback, Kess and an Adventure, Nashi and an Adventure, two Uncivil Unrests.

**Not certain, so not filed:** Magus of the Will with Kheru Spellsnatcher face down from the graveyard; which of two Armies amass asks for.

**An older case depends on the seed:** `SOC/advanced-reconstruction` exiles one of two cards at random and expects one of them. It passes with its own seed and fails with 7, 10 and 11.

The cards are in the corpus already, so nothing is promoted by this wave.
