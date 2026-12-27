# Thirty-eighth wave of host B (W38)

27 December 2026 (UTC). Base: the preview branch with Landings 30 to 40 (`83057101cee`), kit `B43F`, tasks `B1173` to `B1180` and `R043`.

| | |
|---|---|
| Cards | 92 accepted, 6 parked, of 98 |
| Where they come from | 82 cards of the preview without scenarios (77 accepted), and 16 parked cards whose failing case passes now (15 accepted) |
| Cases | 1175, all pass on both boundaries |
| Reader | 1172 of 1175 first answers agree |
| Read by the orchestrator | 20 random cards, every case: all facts right, one title wrong (corrected) |
| Logged changes of facts after a run | 94, each with its rule |
| Cards decided by the orchestrator | 26, each with a written reason |
| Faults found | 8, each with its smallest case in `faults/` |

**The wave needs Landing 41 or later as its base**, with the repairs of the preview.

**Four of the returned cards are on the parked list of host A:** Fight with Fire, Kessig Naturalist // Lord of the Ulvenwald, Rousing Refrain and Tundra Fumarole. They are accepted here. That list is not changed.

**Parked.**

| Card | What goes wrong | Kind |
|---|---|---|
| Obeka, Brute Chronologist; Ultima | the turn ends by an effect while the player has more than seven cards: the discard of the cleanup step (724.1e, 514.1) is asked, and each answer is refused (`no_priority`). The same as Time Stop and Discontinuity of host A | engine, both |
| Hex Parasite | the player must choose how many counters of each kind are removed (608.2d, ruling of 2011-06-01); only the number is asked | engine, both |
| Xantcha, Sleeper Agent | she died in response: the player who controlled her must lose 2 life (608.2h). Nobody loses life | engine, both |
| Akki Battle Squad | a modified creature attacks: `event_apply` (603.2). It is on the list of host A for the same fault | engine, both |
| Sublime Epiphany | the older fault is there still: a copy of the creature that the same spell returned is not made (608.2h) | engine, both |

**Faults.** The files in `faults/` are no part of the corpus. They fail now, on purpose: each `.check` says what the rules say.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A creature is sacrificed to Ashnod's Altar while the spell is paid | 601.2g, 605.3a | stops | the altar activated before the cast; Lotus Petal, which sacrifices itself. The mana ability is never offered during a payment (`cannot_pay`), also with Phyrexian Altar and with any spell. It matters for the rulings of Foul-Tongue Invocation, Draconic Roar and Scaleguard Sentinels |
| 02 | The first of two Interdicts waits while the second one has countered the ability that both target | 608.2b | player view only, stops: `IncompleteKnowledge` | one Interdict; the engine itself (native) plays the case right, only the player view stops |
| 03 | The Ruinous Wrecking Crew is cast with X = 0 and chooses no mode | 700.2d, 107.3 | player view only, stops | X = 1 with no mode chosen. The engine opens a mode question with the maximum zero and the player view cannot read it (`OutOfRange mode_selection`). The same when it is copied or flickered |
| 04 | A copy of a creature spell that chooses something as it enters | 707.10f, 614.12a | stops: `invalid_in_flight_cursor` | a copy of Clone, of Zhur-Taa Goblin (riot) and of any creature without a choice; a Clone that copies Lavabrink Venturer. Wrong with Lavabrink Venturer (odd or even), Dauntless Bodyguard (a creature), Gollum, and with Xantcha and Abby (an opponent): the engine stops as the copy resolves (`invalid_in_flight_cursor`) |
| 05 | A creature with devour that one spell exiles and returns may devour | 702.82a, 614.12 | stops | devour of a creature that is cast or that Zombify returns; Dauntless Bodyguard with Cloudshift. The engine asks and then refuses every answer, also "none", and with no other creature it asks too. The same with Gluttonous Slime. It looks like Messenger Jays with Words of Waste (my note of today): a question inside the second event of one resolution |
| 06 | A token copy of a creature that escapes with a counter is made without the counter | 707.2, 702.138c | stops | a Clone of the same creature; the same creature with Cloudshift and with Zombify. The engine stops as the token is made (`program_evaluation`), also with Pharika's Spawn and with two creatures whose counters depend on the cast: Scaleguard Sentinels, and Freestrider Commando, whose token must get its two counters because it was not cast, and with Myojin of Blooming Dawn |
| 07 | With Leader, Super-Genius one spell lets two creatures connive, each with one more card | 701.50, 614.1a | player view only, stops: `IncompleteKnowledge` | one creature that connives with Leader; the same spell without Leader; the engine itself (native) plays it right. The player view stops at the last question of the spell |
| 08 | The combat trigger of Hand of Vecna does nothing without an equipped creature or a creature named Vecna | 608.2b, 609.3 | stops | the same with the Equipment attached. The engine stops as the trigger resolves (`program_evaluation`), so the card ends the game in the first combat in which nobody holds it. The card was accepted with W30: all my cases there had an equipped creature |

**Number 1 is the most general one.** No mana ability with the cost "sacrifice a creature" can be used while a spell is paid.

**A sweep looked for crashes.** Each permanent of W28 to W37 (2056 permanents) was put through short treatments without facts: cast, copied, stolen, flickered, countered, with counters, with three players, at the end of the turn. The numbers 3 to 6 and 8 come from it.

**Seen, but no fault of the rules:** the automatic payment of a cost like {2/R} is not the same on both boundaries (Magmablood Archaic): the engine taps the Mountain, the player view takes the mana of the pool.

**What the blind readers asked for.** The cases are there now, and were read again:

- *Unable to Scream*: a manifested creature card. A morph creature that lost its abilities has no morph cost anyway, so its refusal proved nothing.
- *Baird*: the end step of the opponent. *Caves of Chaos Adventurer*: an attack of another creature alone. *War's Toll*: a land that is tapped for an ability without mana.
- *Rhys, the Evermore*: the refused activation in the combat could not be paid either. It has a Plains now. *Ensign Harry Kim*: a creature that grows after it entered, with the check at the time of the event.
- *Vivien's Stampede*, *Captive Audience*, *Legerdemain*: two attackers, the choice of the other player, a shared type land.

52 cards are on the parked list of host B now, in 35 files.
