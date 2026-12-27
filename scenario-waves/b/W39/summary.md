# Thirty-ninth wave of host B (W39)

27 December 2026 (UTC). Base: the preview branch with Landings 30 to 40 (`83057101cee`), kit `B44`, tasks `B1181` to `B1190`.

This wave is no list of new cards. It is the attack on the first 110 of the 228 cards of the preview whose scenarios the card workers wrote. The questions are the ones of W34 to W37: rulings, copies, a permanent that changes its controller, two replacement effects at once, objects that left, and three players.

| | |
|---|---|
| Faults found | 11, each with its smallest case in `faults/` |
| Cases that pass and show something new | 179, on 105 cards (`more-cases.txt`) |
| Reader | 176 of 181 first answers agree |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A player who hid the fewest items leaves before the reveal, so another player revealed the fewest | 800.4a, 800.4i | wrong result | a player who leaves before the question; no concession. The hidden choice of the player who left still counts. The same with Wheel of Misfortune (the highest number) and with Prisoner's Dilemma (each opponent) |
| 02 | The target opponent of Bill Ferny is illegal and gains nothing, so no Treasure is made | 608.2b | wrong result | the Horse is gone (nothing happens, as it should); a legal opponent. The Horse stays, but "If they do" counts as done: Bill Ferny leaves the combat and three Treasures come. The same when the target opponent concedes |
| 03 | The player who sacrifices the creature enchanted with Strangling Grasp loses 1 life | 608.2h, 608.2c | wrong result | another permanent is sacrificed. "That player" is looked up through the Aura, which is attached to nothing any more. In a real game this is the usual case: the opponent has only that creature, or chooses it |
| 04 | The new controller of a prepared Whiplash Wordsmith casts Vicious Verse on an opponent | 109.5, 601.2c | stops: `illegal_target_decision` | the owner casts it. "Target opponent" is read from the former controller: the own opponent is refused, and the caster can target themself (then nothing happens). Ruling of 2026-08-21: only the current controller can cast the copy |
| 05 | A Clone of a flipped permanent is an unflipped copy of the card | 707.2, 110.5 | wrong result | a Clone of the card before it flips. The copy enters as the flipped half. Also with Nezumi Graverobber |
| 06 | After Gift of Doom is turned face up and its player passes, the other player gets priority again | 117.3c, 117.4, 116.2b | stops | a card that is turned face up without a choice (Aphetto Alchemist). The passes from before the special action still count, so the spell on the stack resolves, or the phase ends, after one pass. It also happens when the Aura is attached to nothing |
| 07 | Belt of Giant Strength that is equipped after Turn to Frog makes the creature 10/10 | 613.7e | wrong result | the Belt is cast after the Frog. The Equipment keeps the timestamp of the moment it entered, also when it moves from one creature to another. Also: Mirror Shield equipped after Heliod's Punishment gives no hexproof |
| 08 | Neko-Te is destroyed with its trigger on the stack, so the creature untaps as usual | 611.2b | wrong result | the Equipment leaves after the trigger has resolved. The effect starts and has no end any more. The same with Somnophore |
| 09 | Leatherhead enters without her hexproof counter while Solemnity is on the battlefield | 614.6, 122.1b | stops | a +1/+1, -1/-1, shield or wish counter under Solemnity. The engine stops. The same with the indestructible counter of Myojin of Blooming Dawn |
| 10 | Mox Diamond is put into the graveyard while Doubling Season is on the battlefield | 614.6, 614.12a | stops | a land is discarded; Solemnity, Panharmonicon or Rest in Peace in the place of Doubling Season. The engine stops with each effect that multiplies tokens or counters (Hardened Scales, Parallel Lives, Anointed Procession, Corpsejack Menace, Adrix and Nev, Worldwalker Helm), under any player's control |
| 11 | A creature that dies as Giant Growth ends in the cleanup step gives the active player priority in that step | 514.3a, 704.3 | wrong result | a trigger in the cleanup step gives priority (it is in the foundation cases). With a state-based action alone the engine goes on to the next turn, so nobody can act and there is no second cleanup step. The same when a player loses in the cleanup step (Angel's Grace with three players) |

**The general ones:** 11 (a state-based action in the cleanup step gives nobody priority), 7 (an Equipment keeps its old timestamp when it is attached), 8 (a duration "for as long as" starts after its source left) and 1 (a hidden choice of a player who left). **9 and 10 stop the engine.** They come from a sweep without facts, which puts each permanent through usual treatments and looks only for stops.

**Two of them hide in cards that look finished.** Strangling Grasp (3) works only when another permanent is sacrificed. Bill Ferny (2) gives three Treasures although the target opponent is illegal.

**A blind reader found number 11.** The case had taken the turn number of the engine; the reader derived another one from 514.3a, and was right.

**Not certain, so not filed:** Echoing Deeps that copies an Echoing Deeps card asks no second choice. 616.1f and the ruling of 10 November 2023 speak for one, 614.5 against it. A copy of Draconic Intervention with two effects "exile it instead" could not be answered.

The cards are in the corpus already, so nothing is promoted by this wave.
