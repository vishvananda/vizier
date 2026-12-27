# Fortieth wave of host B (W40)

27 December 2026 (UTC). Base: the preview branch with Landings 30 to 40 (`83057101cee`), kit `B44`, tasks `B1191` to `B1201`.

This wave is no list of new cards. It is the second half of the attack on the 228 cards of the preview whose scenarios the card workers wrote (118 cards; W39 had the first 110). The questions are the ones of W34 to W39: rulings, copies, a permanent that changes its controller, two replacement effects at once, objects that left, and three players.

| | |
|---|---|
| Faults found | 7, each with its smallest case in `faults/` |
| Cases that pass and show something new | 192, on 112 cards (`more-cases.txt`) |
| Reader | 192 of 193 first answers agree |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | The attacking player leaves in the combat and another player casts Lightning Bolt in the same combat | 800.4j, 117.1a | stops | the player who left was not the active player; only passes after the concession; the same cast in the main phase. The engine stops with "combat has no active player" in each step of the combat |
| 02 | Court of Locthwain is destroyed with its upkeep trigger on the stack, and the monarch may still cast the exiled card without paying | 113.7a, 607.2a, 608.2h | stops: `did not offer the declared mode choice` | the Court is still on the battlefield. "Cards exiled with this" finds nothing when the source has left before the ability resolves. Also Scarlet Witch, Chaotic Avenger (no cast is offered) and Journey to the Lost City (on a 20 nothing enters). The same family as number 7 of W34, the Wizard's Spellbook |
| 03 | Day of Judgment destroys Krovikan Horror and Grizzly Bears, and their owner puts the Bears on top, so the Horror returns | 404.3 | stops: `no pending object choice` | the Bears die later than the Horror. The owner is never asked, the engine takes an order of its own, and the Horror stays in the graveyard. The line with the order is my guess of the form of the answer |
| 04 | Grizzly Bears attack B and Savannah Lions attack the planeswalker of B, and Jiang Yanggu, Alone triggers for the Bears | 506.5, 603.2 | stops: `no pending object choice` | one attacker only. "Attacks a player alone" is built as "attacks alone" (`AttackingAlone`); the ruling of 21 August 2026 says that attackers of planeswalkers, battles and other players do not matter. The same with two players who are attacked by one creature each |
| 05 | Bonesplitter was destroyed in the main phase, and Tiana asks in the end step whether it returns | 603.7, 608.2d | stops | the question is answered as the first ability resolves. The ruling of 27 April 2018 says that the delayed ability lets the player return the card in the end step, so the choice belongs there; the grammar puts `Optional` around `CreateDelayedTrigger`. Four landed cases of Tiana answer the question early and agree with the engine: they need a change with the repair |
| 06 | Double Major copies the spell Whiplash Wordsmith, and the Wordsmith and its token copy are both prepared | 707.10f, 111.13 | player view only, stops | the Wordsmith alone; a Clone of it; the state while the original spell is still on the stack. Only the view of the opponent stops (`Graph(InvalidObservation)`), as soon as the token has entered prepared. Found by a sweep that cast Double Major on each creature card |
| 07 | Sorcerous Spyglass names Spark Spray, so its owner may not cycle it | 602.5 | wrong result | the named card is a permanent on the battlefield: Mind Stone is refused. The rulings of 19 March 2021 (Spyglass) and 9 September 2022 (Peacekeeper) name each zone. The same with unearth from the graveyard and with Pithing Needle; and Anointed Peacekeeper does not raise the price of cycling, unearth and reinforce |

**The general ones:** 2 (what was "exiled with this" is lost when the source has left before the ability resolves; three cards show it), 7 (a chosen name does not reach cards in the hand and the graveyard; three cards show it) and 1 (the combat of an active player who left; **it stops the engine**, with Grizzly Bears alone).

**Number 5 needs a look at old cases.** Four landed cases of Tiana, Ship's Caretaker answer the question of the delayed ability as the first ability resolves. They agree with the engine and not with the ruling, so they must change together with the repair.

**Number 3 may be a decision of yours.** Our guide for writers says that no fact depends on the order of a graveyard. If the engine leaves the order out on purpose, strike the number.

**Number 6 comes from a sweep without facts** over 1,778 permanents of the kit. It casts Double Major on each creature card and looks only for stops.

The cards are in the corpus already, so nothing is promoted by this wave.
