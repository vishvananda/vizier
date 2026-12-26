# Twenty-fourth wave of host B (W24)

26 December 2026 (UTC). Base: Landing 17 (`455feade46d`), kit `B31`, tasks `R026` and `B1012` to `B1060`.

| | |
|---|---|
| Cards | 569 accepted and 21 parked, of 590 |
| Cards that were parked before (`R026`) | 2: 2 pass now, 0 stay parked |
| New cards (`B1012` to `B1060`) | 588: 567 accepted, 21 parked (3.6 %) |
| Cases | 3,732, all pass on both boundaries |
| Cards of the half of host A | 428 |
| Cards without a support record | 0 |
| Reader | 3,721 of 3,733 first answers agree. Of the 12 differences, two came from one mistake of the writer (*Shefet Monitor*: a fact that depended on the shuffle; it is dropped). The others are slips of the reader (a wrong count, step or turn) or results of a coin or a shuffle that nobody can derive; no fact was changed to agree with the engine |
| Read by the orchestrator | 5 to 12 cards of every new task, the note of every parked card, and an audit of 20 random cards with 116 cases (seed 24): 20 right, 0 wrong, 0 empty |
| Logged changes of facts after a run | 300, each with its rule |
| Cards decided by the orchestrator | 108, each with a written reason |

**What the blind reader found.** The reader objected to 32 cards whose scripts had passed on both boundaries and the check of the tool. 26 of them have further cases now, four have a changed case, and two were accepted as they were, with a written reason. The most common gaps:

- "Your upkeep" or "your end step" with no case that goes through the same step of the opponent.
- A count that is equal to another number in the case, so that the script does not show what is counted (attacking creatures or attacked opponents, Caves or the mana from Caves).
- A limit on a choice or a search that no case refuses with the wrong object.
- A condition ("if you control no creatures") with no case in which only the other player makes the difference.

**Parked, new cards.**

| Card | What goes wrong | Kind |
|---|---|---|
| Kitt Kanto, Mayhem Diva | a may with two creatures is done with only one | engine |
| Phoenix Chick | an ability that returns its card from the graveyard works on the battlefield | engine |
| Unsettled Mariner | counter an ability unless its controller pays stops | engine |
| Nine Lives | damage of two sources at once is prevented as one | engine |
| Haruspex | removing x counters for a mana ability never ends | engine |
| Petalmane Baku | removing x counters for a mana ability never ends | engine |
| Leela, Sevateem Warrior | the first draw of the draw step triggers too | engine |
| Melkotian Adjudicator | the mode of a triggered ability is not seen as chosen | engine |
| Adeline, Resplendent Cathar | the planeswalker an attacking token attacks is not asked | engine |
| Way of the Warlord | the second target of a granted loyalty ability gets the wrong player | engine |
| Archmage Ascension | two replaced draws are asked before the first is carried out | engine |
| The Temporal Anchor | PlayerView action binding InvalidAction intent Some PlayLand object EntityI | engine |
| Kotis, Sibsig Champion | PlayerView export for player N at revision N Graph IncompleteKnowledge native | engine |
| Rona, Sheoldred's Faithful | PlayerView export for player N at revision N Graph IncompleteKnowledge native | engine |
| Squee, Dubious Monarch | PlayerView export for player N at revision N Graph IncompleteKnowledge native | engine |
| Aloy, Savior of Meridian | the discover choice stops the player view | engine |
| Chimil, the Inner Sun | the discover choice stops the player view | engine |
| Jodah, the Unifier | a found card that is not cast does not stay in exile | grammar |
| Lathiel, the Bounteous Dawn | distribute up to that many is read as exactly that many | grammar |
| Imperial Mask | the script language has no teams | harness |
| The Lord of Pain | another target player than the caster finds no target | lowering |

**Seen on the way, not parked.**

- *Resolute Survivors*, *Trueheart Twins*, *Vizier of the True*: a creature that was exerted stops the engine (`event_apply`) when its controller takes an extra turn right after that turn. With a turn of the opponent between, all is right; the cases use that.
- *Spinnerette, Arachnobat* has cases with the Attraction *Information Booth*, which waits for the lit numbers of Attractions. If that card is still not published, *Spinnerette* waits with it.
- *Aven Farseer*: no case turns up a permanent that is no creature; the kit has no such card.

**Tool.** The writer guide has the answer forms of about 100 more cards. One repair takes effect with kit `B32`: a cost of five symbols such as `{2/W}` can be paid with one mana of each color in the check of the tool.
