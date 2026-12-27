# Forty-second wave of host B (W42)

27 December 2026 (UTC). Base: the preview branch with Landings 30 to 40 (`83057101cee`), kit `B46`, tasks `B1222` to `B1233`.

This wave is no list of new cards. It is an attack on 132 landed cards that no attack has seen, in the same way as W41, and the first half of the sweep over all landed permanents.

| | |
|---|---|
| Faults found | 9, each with its smallest case in `faults/` |
| Cases that pass and show something new | 216, on 129 cards (`more-cases.txt`) |
| Reader | 215 of 216 first answers agree |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Ray of Command untaps Merieke Ri Berit and takes it, so the creature that it holds is destroyed | 611.2b, 603.7c | stops | Twiddle, Act of Treason and Control Magic on the same Merieke; Ray of Command on a Merieke that holds nothing. The engine stops with `event_apply` |
| 02 | White Knight has protection from black, Whippoorwill targets it, and Tainted Specter deals 1 damage to it | 615.12, 702.16e | wrong result | Leyline of Punishment in place of Whippoorwill; Whippoorwill against the shield of Healing Salve and against the prevention of Polukranos. The rule of Whippoorwill for one creature does not reach the check of protection |
| 03 | Wand of Ith reveals Find // Finality, whose mana value is 8, and the player pays 8 life | 709.4b, 202.3d | wrong result | an Adventure card in the hand; other effects that read the same split card in the graveyard and in the library. The Wand reads only the first half: 2 life |
| 04 | A cannot draw because of Maralen of the Mornsong, so Words of War deals no damage | 614.17c, 101.2 | wrong result | Enduring Renewal and Asmodeus under Maralen do nothing, as they should. The same fault with Mornsong Aria and with Words of Waste: "the next time you would draw" is applied before the check that the player can draw. The ruling of 1 April 2008 for Maralen says that such effects do not work |
| 05 | Glorious Anthem was destroyed with the trigger of Power Taint on the stack, and the player whose upkeep it is still pays or loses 2 life | 113.7a, 704.5m | stops | the Aura destroyed in place of its host; One Thousand Lashes with its creature gone. The engine stops with `program_evaluation` |
| 06 | B gets control of Icefall Regent with Donate, and the creature that the Regent had tapped untaps | 611.2b, 502.3 | wrong result | "for as long as you control" with Merieke Ri Berit and There and Back Again ends with Donate; the Regent destroyed. The same fault after Ray of Command has taken the Regent and given it back. The ruling of 25 February 2015 says that the creature is no longer affected, "even if you later regain control" |
| 07 | A controls two changelings and casts Lazotep Reaver, and A chooses which of the two gets the counter | 701.47a, 702.73a | stops: `invalid_resolution_effect` | one Army; two Armies when the same effect has asked something before (Toll of the Invasion, Commence the Endgame). Where amass is the first thing that the effect does, the engine stops with `invalid_resolution_effect`: ten cards tried, also with Maskwood Nexus. Found by the sweep |
| 08 | Turn to Frog takes all abilities from Summon: Primal Odin with one lore counter, and it stays on the battlefield | 714.4, 613.1f | wrong result | each Saga with its chapter abilities. The engine sacrifices it at once. The same with Lignify and with Dress Down. The ruling of 6 June 2025: "a Saga that somehow loses all of its chapter abilities will not be sacrificed as a state-based action" |
| 09 | B sacrifices Rest in Peace for Perforating Artist while C discards a card, and that card is exiled | 101.4, 614.1a | wrong result | two players who both sacrifice; a Rest in Peace that stays. The engine does all sacrifices first and then all discards. The same when C discards and B sacrifices in the other order, and with Osseous Sticktwister. The rulings of both cards say that the players sacrifice and discard at the same time |

**The game stops:** 1 (`event_apply`), 5 (`program_evaluation`) and 7 (`invalid_resolution_effect`).

**The general ones:** 7 (every card whose effect begins with amass, and each player with two changelings or *Maskwood Nexus*), 4 ("the next time you would draw" and a player who can't draw), 2 (damage to one creature that can't be prevented, and protection), 8 (a Saga that has lost its chapter abilities) and 9 (each player makes a choice, and the different actions are one event).

**Number 6 is another form of 611.2b** beside W39 number 8: there the effect began although its duration was over already, here it does not end when another player gets the source.

**Seen again, without a file of their own:**

- A player concedes while another player is asked for a payment (*Daze*, *Hexing Squelcher*, *Owlin Shieldmage*, *Heartwood Storyteller*, *Purging Stormbrood*): the player view stops, W41 number 24.
- *Conduit of Worlds* casts a card with kicker, and the kicker is never asked: W37 numbers 4 and 5.
- *Queen Allenal of Ruadach* beside *Parallel Lives*: the player is not asked for the order (616.1): W37 number 13.

**A claim that I took back:** the enchanted creature of *Endless Evil* leaves with the trigger on the stack. The engine makes no token, and it is right: the rulings of *Mechanized Production* and *Followed Footsteps* say so. The Aura is attached to nothing as it goes to the graveyard.

**The sweep without facts** (`scripts/scenario-kit/sweep.py`) runs over all landed permanents with rules text. Number 7 comes from it. About half of the 19,900 permanents are done; the rest comes with W43. Left out, because their text names cards that are not in the pack: *Oracle of the Alpha*, *Sanguine Brushstroke*, *Nivea, Beloved Battlemage*.

The cards are in the corpus already, so nothing is promoted by this wave.
