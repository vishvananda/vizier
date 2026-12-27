# Forty-ninth wave of host B (W49)

27 December 2026 (UTC). Base: the preview branch with Landings 35 to 46 (`2565023590d`), kit `B52`, tasks `B1296` to `B1315`.

The second half of the attack on the 351 cards that the list of alpha marks with `worker`: the other 219 cards. With W48 this list is done.

| | |
|---|---|
| Faults found | 15 files in `faults/`, each the smallest case |
| Cases that pass and show something new | 256, on 179 cards (`more-cases.txt`) |
| Reader | 256 of 258 first answers agree |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | With two lands, Fires of Invention lets A cast Stomp, a spell of mana value two, for nothing | 715.3b, 601.3e | stops | three lands, the mana value of Bonecrusher Giant. The same with one half of a split card (Invert // Invent) |
| 02 | With one land, Fires of Invention does not let A cast Welcome Home, a spell of mana value seven, for nothing | 715.3b, 601.3e | stops | Welcome Home is paid; seven lands |
| 03 | An unearthed creature is exiled in the place of the return to the hand, and Paradoxical Outcome draws no card for it | 702.84a, 614.6 | wrong result | permanents that return to the hand; those that another player owns |
| 04 | C, whose only creature will be sacrificed, leaves the game while B chooses between two creatures for Papalymo Totolymo | 800.4a, 101.4 | player view only, stops: `IncompleteKnowledge` | the same without a concession; Extract a Confession with the concession; C has no creature. It fails too when B concedes, asked or after the choice |
| 05 | B, whom Gluntch asks for a creature, concedes in place of an answer | 104.3a, 800.4a | stops: `decision_pending` | C concedes while B is asked. A player who is asked for a vote, a number or a sacrifice may concede |
| 06 | Scholar of New Horizons puts Hallowed Fountain onto the battlefield tapped, and A does not pay two life | 614.12a, 608.2d | stops: `invalid_in_flight_choices` | a basic Plains; Canopy Vista; the Fountain into the hand; Windswept Heath finds the Fountain. The last answer in the script is a guess |
| 07 | B takes Whiskervale Forerunner with Act of Treason and casts Giant Growth on it, which is the second spell of B with this target | 603.2, 109.5 | stops | Act of Treason alone triggers nothing. Whiskerquill Scribe has the same fault. The rulings of 2024-07-26 say it for a changed target and for a copy: only if the creature has not been the target of a spell or ability that you control this turn |
| 08 | A casts Village Rites from the top of the library with Falco Spara: a counter is removed and a creature is sacrificed | 601.2f, 118.8a | refused | the same spell from the hand; a spell without a sacrifice from the library. Casualty (Audacious Swap) is refused too, and the ruling of 2022-04-29 names casualty |
| 09 | After the second mode of Display of Dominance the opponent counters a creature spell with Counterspell | 110.1, 115.1 | stops | the same without Display; Lazotep Plating. The instant Shock cannot be countered either |
| 10 | The target of the first mode of Steal the Show concedes while asked what to discard, and the second mode still deals its damage | 104.3a, 800.4a | stops: `invalid_in_flight_cursor` | a player who is not asked concedes; the same with two players |
| 11 | The target of Kaito's Pursuit concedes while asked which two cards to discard | 104.3a, 800.4a | stops: `decision_pending` | the same moment with Sonic Shrieker, where the player discards one card |
| 12 | The active player assigns the combat damage of the creature that attacks C before A assigns that of the creature that attacks A, with Defensive Formation of A | 802.5, 101.4 | player view only, stops | the same case with A first passes, which is the wrong order; the engine without the view of a player takes both orders |
| 13 | B concedes while A is asked whom the Goblin of Squee, Dubious Monarch attacks, and the Goblin attacks C, the only defender left | 508.4, 800.4a | stops: `event_apply` | the same without the concession; with four players the question comes again |
| 14 | B concedes while A is asked whom the Human of Winota, Joiner of Forces attacks, and the Human attacks C, the only defender left | 508.4, 800.4a | stops | the same without the concession; B concedes while A chooses the card |
| 15 | Gaddock Teeg stops Virtue of Courage, whose mana value is five | 101.2, 601.3 | player view only, stops | the view refuses a card without an Adventure and one half of a split card. Welcome Home gives the same answer |

**A player who leaves while somebody is asked: 4, 5, 10, 11, 13 and 14.** These belong together with the clash of W48 (1, 2 and 3). There are four forms:

- the player who is asked cannot concede at all, `decision_pending` (5, 11; W48 3);
- the player who is asked leaves (10), or another player who takes part leaves (W48 1 and 2), and the rest of the resolution stops, `invalid_in_flight_cursor`;
- another player leaves and only the view of a player stops, `IncompleteKnowledge` (4);
- a defending player leaves while the attacker is asked whom a new attacker attacks. *Squee* stops, `event_apply` (13); the Human of *Winota* enters and does not attack (14). With four players the question comes again and all is right, so only the step from two defenders to one is wrong.

**Cards with an Adventure: 1, 2 and 15.** *Fires of Invention* looks at the mana value of the card and not at that of the spell which is cast. The view offers a cast that is not legal under *Gaddock Teeg*, and then finds no payment for it.

**6: the last answer of the script is a guess**, because the engine stops before it. *Hallowed Fountain* must ask for its two life (614.12a) also when another effect lets it enter tapped, and the engine stops at this question. A land that asks nothing works there (*Canopy Vista*), and *Windswept Heath* finds the *Fountain* and asks.

**12 was found by a blind reader**, who asked why the script lets the defending player divide the damage first.

**One fault of W46 is withdrawn.** Number 7 there (*Grasp of Fate*) is right in the engine. The script destroyed the enchantment while its trigger was still on the stack. The two files are gone, and the table of W46 says so.

**What passed.** In the kept cases the second card is most often *Shock* (37 cases), *Cloudshift* and *Murder* (20 each), *Unsummon* (17), *Cackling Counterpart* (13), *Clone* and *Strionic Resonator* (8 each), and all of these agree with the rules on both boundaries.

**Random ordinary combats (`scripts/scenario-kit/combat.py --extras`).** Three players, two turns, with refused attacks and blocks, and creatures that change sides: seeds 1 to 1,200, 11 differences from the model. All of them are known: nine are fault 1 of W47 (the view of a player refuses the empty block of a player without creatures after the attacked player has left), two are fault 5 of W47 (haste is lost when the player who gave it leaves). The runs go on.

**Older cases on this base.** 17,081 landed cases ran again on the engine of this preview, in a pack of 6,900 cards. Two fail, both of *Machine God's Effigy*: the number of a copied ability depends on the cards that are in the pack, so this is no fault of the game. The other 83,000 cases were not run. The changed forms (`scripts/scenario-kit/changed.py`) find more, so they run in the place of the plain cases. The token copies have begun and will be in the next report.

The cards are in the corpus already, so nothing is promoted by this wave.
