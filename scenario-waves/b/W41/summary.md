# Forty-first wave of host B (W41)

27 December 2026 (UTC). Base: the preview branch with Landings 30 to 40 (`83057101cee`), kit `B45`, tasks `B1202` to `B1221`.

This wave is no list of new cards. It is an attack on 220 landed cards that no attack has seen. Their texts have the most of the shapes in which the last seven waves found faults: two replacement effects at once, copies, casts from other zones, delayed and linked abilities. The questions are the same: rulings, copies, a permanent that changes its controller, objects that left, and three players.

| | |
|---|---|
| Faults found | 24, each with its smallest case in `faults/` |
| Cases that pass and show something new | 341, on 206 cards (`more-cases.txt`) |
| Reader | 338 of 344 first answers agree; two of the six differences are now numbers 19 and 22 |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Saheeli copies a converted Soundwave, and the token converts when an instant with an odd mana value is cast | 707.8a, 701.27a | wrong result | the card itself converts in the same state. The same with a token copy of Duskwatch Recruiter that Tamiyo, Compleated Sage makes: it never becomes Krallenhorde Howler |
| 02 | Lidless Gaze lets A play the morph card of B, and A has mana for the face-down cast | 702.37c, 601.3 | player view only, stops: `InconsistentFact` | the native boundary; a morph card of A; the same state with less than three mana. The player view stops with `InconsistentFact("offer.ability_source")` before anybody casts. The same with Outrageous Robbery, Psychic Intrusion and Predators' Hour |
| 03 | Strionic Resonator copies the trigger of Casey & Raph, Hotheads, and both modes of the copy get new targets | 707.10c, 115.7d | stops: `illegal_target_decision` | the copy keeps both targets; only the first target is changed. Each answer for the second target is refused |
| 04 | A with Cleric Class and Rhox Faithmender gains 3 life and doubles first, which gives 7 | 616.1 | wrong result | each effect alone. The engine never asks and always adds first (8 life). The same family as Rain of Gore beside Rhox Faithmender |
| 05 | Chain of Vapor returns a token, and its controller is asked whether to sacrifice a land | 608.2h, 111.7 | player view only, stops: `IncompleteKnowledge` | the native boundary; a card instead of the token; a token whose controller has no land, so nothing is asked. Only the player view stops (`Graph(IncompleteKnowledge)`) |
| 06 | The only creature of B is Alexios, which cannot be sacrificed, and Skull Storm takes half of the life of B | 101.2, 701.21a | wrong result | a player without a creature loses half. "Each opponent who can't" seems to be built as "controls no creature" |
| 07 | B leaves with the trigger of Assault Suit on the stack, so nobody gains control and the creature stays tapped | 800.4b, 608.2c | wrong result | the answer "no". Control stays with A, but the creature is untapped. The answer "yes" may be impossible here (608.2d); in both readings the creature stays tapped. The same family as Bill Ferny |
| 08 | A takes Temperamental Oozewagg with Confiscate | 303.4a, 613.1b, 700.9 | **the process ends** | **the engine process ends** (`unexpected EOF`, probably an endless recursion): whether the Oozewagg is modified depends on who controls the Aura and the creature, and the Aura decides that. Act of Treason on it works, and Confiscate on another creature beside it. Confiscate on your own Oozewagg ends the process too. **Seven landed cards do it**: also Dalakos, Crafter of Wonders; Guardians of Oboro; Zamriel, Seraph of Steel; Kor Blademaster; Envoy of the Ancestors; Kodama of the West Tree. Each is a creature with a static ability for equipped or modified creatures (you control). Permanents with such a text that are no creatures are right, for example Invigorating Hot Spring |
| 09 | A casts Raven's Crime from the graveyard with Festival of Embers, pays one life and discards no land | 702.81a, 601.2 | refused | Shock cast through the Festival; the same card with its retrace cost. The same family as the flashback card that is not offered for its mana cost |
| 10 | B chooses its own Grizzly Bears for Echo Chamber, C takes them, and the ability does nothing | 608.2b | wrong result | two players, where A takes the creature. The target is checked as "a creature of an opponent" and not of the opponent who chose it, so this may concern each "an opponent chooses target creature they control" |
| 11 | Lotus Vale and Scorched Ruins enter together, and the second one may not take the two Plains that the first one took | 614.13b | wrong result | two different pairs, `[1,2]` and `[3,4]`. The engine offers and takes the same pair again, and Scorched Ruins goes to the graveyard |
| 12 | Séance makes two tokens with Doubling Season, and both are exiled at the next end step | 400.2, 603.7a | player view only, stops: `IncompleteKnowledge` | the native boundary; Séance without Doubling Season; Doubling Season with Felhide Spiritbinder, Flameshadow Conjuring, Mimic Vat and Inalla. The player view stops (`recipient graph stack references: IncompleteKnowledge`) as soon as the delayed ability is on the stack |
| 13 | B attacks A and the Jace of A at the same time, and Cunning Rhetoric triggers once | 603.2c | wrong result | two attackers at the player; two attackers at the planeswalker. The grammar groups the attack `per: Defender`, so the text "you and/or one or more planeswalkers you control" gives one trigger for each of them |
| 14 | Strionic Resonator copies the trigger of Riptide Entrancer, and the copy gets another creature of the same player | 707.10c | refused | the copy keeps its target; a new target for a copied trigger whose filter does not speak of the event. The eligible new targets seem to be computed without the event, so "that player" is nobody. The same with Wakka, Devoted Guardian |
| 15 | Seedborn Muse untaps a creature with a wind counter in the untap step of the opponent, and Freyalise's Winds does nothing | 502.3, 614.1a | wrong result | an untap by Twiddle in a main phase keeps the counter. "During its controller's untap step" is read as "during an untap step" |
| 16 | Keldon Twilight tells A to sacrifice a creature, and A may not name the creature with Assault Suit while the Hill Giant is there | 101.2, 701.21a | wrong result | Skull Storm with such a creature and one other: the other one is taken. Here the engine takes the answer and then sacrifices nothing. The ruling of 7 November 2014 says: "You can't try to sacrifice the equipped creature, fail, and therefore ignore the effect" |
| 17 | A Clone copies Living Lore and exiles Shock, so it is a 1/1 | 614.5, 707.5 | refused | Living Lore itself; a Clone of Grizzly Bears. The engine asks again and again what to copy, also with an empty graveyard, so **the game never goes on** |
| 18 | Zombify returns Living Lore, which exiles Divination and is a 3/3 | 607.2a, 614.1c | wrong result | Living Lore cast from the hand. After Zombify the card is exiled too, but Living Lore is a 0/0 and dies |
| 19 | A skips the draw step with Fasting, and the main phase begins | 500.11, 614.10 | wrong result | each card with "Skip your draw step" (Necropotence and ten others) goes on to the main phase. With Fasting only the draw is left out: the draw step begins, and both players get priority in it. Found by the blind reader, whose answer was right and not the one of the writer |
| 20 | A casts Afterlife from the Loam with four mana and four cards exiled by delve, and Elemental Mascot exiles nothing | 702.66a, 601.2h | wrong result | a spell for four mana; a spell that The Fire Crystal makes cheaper. Creatures that convoke Artistic Refusal are right too: they do not count as mana. For delve the engine seems to count the total cost |
| 21 | A skipped the draw with Island Sanctuary, and Grizzly Bears attack the Jace of A | 508.1b, 508.1c | refused | the attack on A is refused, as it should be; the same attack on Jace without the skip, and under Ghostly Prison |
| 22 | Zur's Weirding was applied to the draw of B and nobody paid, then Notion Thief gives that draw to A, who draws the card | 614.5, 616.1f | stops | two Notion Thieves; two Weirdings; the Weirding alone. After the Thief has changed the player, the same Weirding is offered a second time, now for the draw of A. The ruling of 16 March 2018 for Notion Thief says: "Each effect can be applied to the card draw only once" |
| 23 | Cackling Counterpart makes a token copy of Adipose Offspring, and the copy makes an Alien token | 707.2, 702.119a | stops | a Clone of the Offspring; the Offspring with Cloudshift. A token that an effect creates as a copy stops with `zone_trigger_missing_metadata`: the trigger asks for the emerge cost, and nobody has cast the token. Found by the sweep |
| 24 | B concedes while Spelltithe Enforcer asks B to pay one mana, and the game goes on between A and C | 104.3a, 800.4a | stops | the same moment with Aether Barrier, whose text is the same; a concession with the trigger on the stack. The engine stops with `unsupported_trigger_effect`. Found by the sweep |

**The game stops or never goes on:** 8 (**the engine process ends**, with seven landed cards), 17 (the same question without end), 23, 24; and in the player view alone 2, 5 and 12.

**The general ones:** 1 (a token copy of a double-faced card does not turn over, with both cards that were tried), 20 (what delve replaces counts as mana that was spent), 16 and 6 (a creature that cannot be sacrificed, once as an answer and once as "can't"), 14 and 3 (new targets for a copied trigger), 10 ("an opponent chooses target creature they control"), 13 ("you and/or one or more planeswalkers you control"), 19 (an optional skip of a step) and 22 (one replacement effect twice on the same draw).

**Number 22 rests on my reading of 614.5:** the draw that Notion Thief gives to A is a modified event of the draw to which the Weirding was applied. The ruling for Notion Thief says the same for two Thieves. If you read it differently, strike the number.

**Number 19 was found by a blind reader**, and a blind reader gave the same answer as I for number 22. In both cases the writer had taken the fact from the engine.

**Seen again, without a file of their own:**

- A Clone of a creature that "enters with your choice of" a counter (*Flycatcher Giraffid*) or with tribute (*Nessian Demolok*): W37 number 2.
- A creature that asks for something as it enters, exiled and returned by one spell (*Ravenous Gigantotherium*, *Zombie Brute*, *Living Lore*): W38 number 5.
- A token copy of a creature that enters with a counter "if you cast it from your hand" (the *Myojin* cards) or that escapes with one (*Phoenix of Ash*, *Underworld Rage-Hound*): W38 number 6.
- An indestructible or deathtouch counter under Solemnity (*Myojin of Roaring Blades*, *Kappa Tech-Wrecker*): W39 number 9.
- Double Major on *True-Name Nemesis*: W38 number 4. On a creature that enters prepared: W40 number 6.
- *Tainted Remedy* with *Honor Troll*: the player is not asked for the order. It is the family of number 4.

**Not certain, so not filed:** *Gaea's Liege* that has left before its ability resolves (does the land become a Forest?); *Echo Chamber* with two opponents who both control creatures (I found no form in which A names the opponent).

**The sweep without facts** (`scripts/scenario-kit/sweep.py`) runs over all landed permanents with rules text. Numbers 8, 23 and 24 come from it. About 3,950 of 19,900 permanents are done; what the rest finds comes with W42. Left out, because their text names cards that are not in the pack: *Oracle of the Alpha*, *Sanguine Brushstroke*, *Nivea, Beloved Battlemage*.

The cards are in the corpus already, so nothing is promoted by this wave.
