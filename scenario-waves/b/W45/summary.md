# Forty-fifth wave of host B (W45)

27 December 2026 (UTC). Base: the preview branch with Landings 30 to 40 (`83057101cee`), kit `B49`, tasks `B1258` to `B1269`.

This wave is no list of new cards. It is an attack on 132 landed cards that no attack has seen, in the same way as W41 to W44. This time the cards are those that speak of combat: "attacks", "blocks", "defending player", goad, damage to the attacked player. Beside it there are two new tools of the scenario kit, `combat.py` and `changed.py`.

| | |
|---|---|
| Faults found | 5, each with its smallest case in `faults/` |
| Cases that pass and show something new | 181, on 122 cards (`more-cases.txt`) |
| Reader | 182 of 182 first answers agree |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Thunder Lasso: the equipped attacker returns to hand in response, and the target creature of the defending player is still tapped | 508.5, 608.2h | wrong result | the attacker stays; Ray of Command takes the attacker out of combat; the trigger of the creature itself (Grimgrin, Siege Dragon, Gouged Zealot, Goblin Vandal); a trigger that the Equipment gives to the creature (Conformer Shuriken). The same fault: Greatsword of Tyr, Heart-Piercer Bow, Lothlórien Blade, Mjölnir, Storm Hammer |
| 02 | Brutal Expulsion returns Think Twice, cast with flashback, and it is exiled | 702.34a | wrong result | Counterspell and Memory Lapse exile it. The same fault: Venser, Shaper Savant |
| 03 | Clockwork Steed with one counter and Doubling Season gets three more and has four | 101.2 | wrong result | one counter put instead of three (three in the end) |
| 04 | Mr. Foxglove: Notion Thief takes the only draw, and A puts a creature card onto the battlefield | 614.6 | player view only, stops: `IncompleteKnowledge` | the native boundary; Notion Thief with nothing to draw; an empty library in the place of the Thief; Braulios of Pheres Band with the Thief |
| 05 | Chaos Defiler: with Darksteel Myr and Grizzly Bears chosen, the Bears are destroyed | 701.8 | wrong result | two permanents without indestructible. The ruling of 2022-10-07 says that one without indestructible is picked. It depends on the seed: the file has a seed that fails |

**The most important one is 1.** It is one fault with at least five cards: a triggered ability of an Equipment that speaks of the defending player does nothing when the equipped creature has left. Any removal spell in answer to the attack shows it.

**2 is of the same family as number 08 of W36** (Neera and a spell with flashback): each way in which a spell with flashback leaves the stack must exile it. A repair in one place would cover both, and perhaps aftermath, which has the same words.

**5 depends on chance.** The file names a seed that fails. Seven of twelve seeds fail.

**Random ordinary combats (`scripts/scenario-kit/combat.py`).** A small model of the combat rules plays random games: plain creatures with keyword counters, planeswalkers, instants for one mana in each step, two or three players, several turns, concessions. The engine runs the same script on both boundaries. So far 2,400 games ran: 1,100 with a small pack and 1,300 with a pack of 7,300 cards. The only fault in them is the attacked planeswalker of W44 (number 2). With the large pack the model finds it by itself, in 21 of 600 combats of two players, and each other game agrees with the model on both boundaries. The run goes on.

**The pack matters, and this is worth knowing for each small test.** With a pack of 80 cards the engine never shows the fault with the attacked planeswalker (number 2 of W44). With 7,300 cards the same scripts show it, in all six forms that were tried. The engine keeps some records only when a card of the pack asks for them. So a test with a small pack can pass although the published pack fails.

**Landed cases in a changed form (`scripts/scenario-kit/changed.py`).** One file with fourteen forms: another player as the owner, a token copy in the place of the card, a cast in the end step of the other player, and others. `phased` ran over the first of five parts of the landed cards: the creature under test phases out and in again before the first action. 4,353 cases fit, 123 gave another result, and none of these is a fault: they are cards that count spells or graveyards, and cases that the added spells do not fit. The other forms are running.

**Landed cases with a silent third player.** The last third ran. In all, 39,218 cases ran, and 246 differences are left when the turn of the third player comes last. Their reasons: tokens that enter attacking and other questions about a player that two players never see, the draw in the first turn, the faults 3 and 4 of W44, and number 17 of W43. Four of them are landed cases in which a player draws from an empty library and loses, although the case does not say so: `OGW/containment-membrane`, `SOM/bonds-of-quicksilver`, `TDC/diviner-of-mist-four` and `THS/portent-of-betrayal`. Their facts are right, but the game has ended there.

**The sweep without facts:** the last quarter of the landed permanents is still running.

The cards are in the corpus already, so nothing is promoted by this wave.
