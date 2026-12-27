# Forty-fourth wave of host B (W44)

27 December 2026 (UTC). Base: the preview branch with Landings 30 to 40 (`83057101cee`), kit `B48`, tasks `B1246` to `B1257`.

This wave is no list of new cards. It is an attack on 132 landed cards that no attack has seen, in the same way as W41 to W43. This time the cards are those whose text speaks of several players ("each player", "each opponent", "defending player", votes), and most new cases have three players. Beside it, landed cases for two players ran again with a silent third player at the table, and the sweep over all landed permanents went on.

| | |
|---|---|
| Faults found | 4, each with its smallest case in `faults/` |
| Cases that pass and show something new | 206, on 129 cards (`more-cases.txt`) |
| Reader | 204 of 206 first answers agree |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Ghouls' Night Out returns a Clone that enters as a copy of Hill Giant, as a black Zombie | 614.12a, 707.2 | stops: `event_apply` | a Clone with nothing to copy; Zombify and Afterlife from the Loam on the same Clone. The game stops at the last choice for the spell, before the card asks. The same with Painter's Servant, which asks for a color |
| 02 | Two creatures attack Jace Beleren, one of them dies in a block, and the other destroys the planeswalker | 506.4, 704.5i | stops: `event_apply` | Jace with 4 loyalty, who stays; no block; the Giant attacks B in place of Jace; the planeswalker dies first and the attacker after it. No special card is needed. The same when a spell removes an attacker (Lightning Bolt, Unsummon) and Jace dies later in that combat, by a spell or by damage |
| 03 | Gut, True Soul Zealot attacks, A sacrifices Grizzly Bears, and the Skeleton attacks B, who also controls a planeswalker | 508.4 | stops | the same without the planeswalker; Phoenix Chick, where the cost is mana; a token that enters attacking without a cost. After the sacrifice the engine asks for a sacrifice again and never whom the token attacks, and no answer goes on. The same with three players |
| 04 | In a game with three players A casts Invigorate for its other cost, and one opponent gains 3 life | 118.9, 601.2b | stops: `did not offer the declared mode choice` | the same with two players. With three the cost is not offered (`did not offer the declared mode choice`), with and without a line for the opponent. The same fault with the splice cost of Roar of Jukai (`cannot_pay`). Varchild's War-Riders is right: there A says who gets the token. With two players `begin_cast` asks for the way to pay, with three it goes straight to the target. The form of the line for the opponent is a guess |

**The most serious one is 2: an attacked planeswalker dies after one of its attackers has left combat, and the game stops.** It needs no special card: two creatures attack, one of them dies in a block, and the other one deals enough damage. A spell that removes an attacker does the same.

**Three players:** 4, a cost of the kind "an opponent gains life". The engine does not offer it as soon as there is more than one opponent.

**The game stops:** 1 and 2 (`event_apply`, on both boundaries), 3 (no answer goes on).

**The cards of this wave are in a good state.** The attack on the 132 cards found only 1 and 2. The two others come from the runs with a third player.

**Landed cases with a silent third player.** 26,145 of 39,218 cases ran. The first run differed in 801 cases. The turn of the third player explains most of them: when that turn comes later, 168 are left. For these I read the cause of each one: whom an attacking token attacks, who protects a battle, which opponent chooses, a player who leaves in place of the end of the game. Not explained in this way are only numbers 3 and 4 and proliferate (W43 number 17). The last third runs.

**The sweep without facts** (`scripts/scenario-kit/sweep.py`): three of four quarters of the landed permanents are done (14,180 cards, 180,754 runs). The third quarter showed nothing new. Left out, because their text names cards that are not in the pack: *Oracle of the Alpha*, *Sanguine Brushstroke*, *Nivea, Beloved Battlemage*.

The cards are in the corpus already, so nothing is promoted by this wave.
