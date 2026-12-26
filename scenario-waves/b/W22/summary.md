# Twenty-second wave of host B (W22)

25 and 26 December 2026 (UTC). Base: Landing 13 (`0a8b8991a31`), kit `B29`, tasks `R016` to `R024`, `B904` to `B917` and `B921` to `B952`. There are no tasks `B918` to `B920`: 36 cards of the old cut have no support record and wait.

| | |
|---|---|
| Cards | 571 accepted and 65 parked, of 636 |
| Cards that were parked before (`R016` to `R024`) | 88: 51 pass now, 37 stay parked |
| New cards (`B904` to `B952`) | 548: 520 accepted, 28 parked (5.1 %) |
| Cases | 3,605, all pass on both boundaries |
| Cards of the half of host A | 364. Since 25 December host B writes both halves |
| Cards without a support record | 0 |
| Reader | 3,604 of 3,617 first answers agree. The 13 differences are slips of the reader or results of a die, a shuffle or a random choice that nobody can derive; no fact was changed to agree with the engine |
| Read by the orchestrator | 3 to 5 cards of nearly every task, the note of every parked card, and an audit of 20 random cards with 118 cases (seed 22): 20 right, 0 wrong, 0 empty |
| Logged changes of facts after a run | 104, each with its rule |
| Cards decided by the orchestrator | 52, each with a written reason |

**What the blind reader found.** The reader objected to 93 cards whose scripts had passed on both boundaries and the check of the tool. 86 of them have further cases now and six have a changed case. One was accepted as it was, with a written reason: the kit has no Saga token for the word "non-Saga" of *City of Death*. The most common gaps:

- A printed word of a target that no case refuses: "opponent", "creature", "nonland", "another", "from a graveyard". For a card with modes, each mode needs its own refusal.
- "Up to one" and "any number of" always used with the maximum, and "you may" never declined.
- A printed threshold ("three or more") without a case just below it.
- "This turn" and "until end of turn" with no case that goes on into a later turn (*Invasion of Azgol*, *Captain James T. Kirk*).
- An X that has the same value in every case (*Timecrafting*, *Purphoros's Intervention*).

**Parked, new cards.**

| Card | What goes wrong | Kind |
|---|---|---|
| Djinn of the Fountain | a card exiled by a mode does not return at the end step | engine |
| Kykar, Zephyr Awakener | a card exiled by a mode does not return at the end step | engine |
| Decadent Dragon // Expensive Taste | a land played from face down exile has no characteristics | engine |
| Umezawa's Jitte | a mode stops while the equipment is attached to nothing | engine |
| Rowan, Scholar of Sparks // Will, Scholar of Frost | a planeswalker cast as the back face enters with the loyalty of the front | engine |
| TARDIS | an attack trigger with if you control a time lord is missing | engine |
| Necron Deathmark | an enters trigger with a creature and a player as targets stops | engine |
| Bloomvine Regent // Claim Territory | an omen that shuffles the library is shuffled into it without a second shuffle | engine |
| Reidane, God of the Worthy // Valkmira, Protector's Shield | another permanent you control becomes the target triggers nothing | engine |
| Asmodeus the Archfiend | only the last card exiled instead of a draw returns | engine |
| Calciform Pools | removing x counters for a mana ability never ends | engine |
| Crucible of the Spirit Dragon | removing x counters for a mana ability never ends | engine |
| Dreadship Reef | removing x counters for a mana ability never ends | engine |
| Fungal Reaches | removing x counters for a mana ability never ends | engine |
| Molten Slagheap | removing x counters for a mana ability never ends | engine |
| Saltcrusted Steppe | removing x counters for a mana ability never ends | engine |
| Invasion of Dominaria // Serra Faithkeeper | the defense of a battle does not follow its counters | engine |
| Vronos, Masked Inquisitor | up to one target for each opponent is refused for a loyalty ability | engine |
| Words of Waste | PlayerView export for player N at revision N Graph IncompleteKnowledge native | engine |
| Words of Wind | PlayerView export for player N at revision N Graph IncompleteKnowledge native | engine |
| The Creation of Avacyn | a card that may not be put onto the battlefield is not put into the hand | grammar |
| Yotia Declares War | a mandatory tap any number is read as may | grammar |
| Frenzied Gorespawn | one target for each opponent is read as up to one | grammar |
| Rules of Acquisition | that opponent is read as the controller after the change of control | grammar |
| Eladamri, Korvecdal | a card revealed from the hand and put onto the battlefield stops | lowering |
| Venser, Fervent Forger | a mode of an enters trigger that acts on a spell stops | lowering |
| Wesley Crusher, Starfleet Cadet | a mode of an enters trigger that acts on a spell stops | lowering |
| Ratchet, Field Medic // Ratchet, Rescue Racer | once each turn after the permanent converted twice | unsure |

The largest group: a mana ability that removes X storage counters never ends. Six lands of that kind stop the engine process; the adapter ends them after 60 seconds.

**Parked, older cards.** 37 of the 88 cards of `R016` to `R024` still fail. They keep their old groups. The largest are the player view that cannot be exported after a hidden choice, and "transform" on a modal double-faced card.

**Tool.** The control that takes a paragraph away says nothing for cards that name themselves in a short form (*Captain James T. Kirk*, *Commander Raffi Musiker*, planeswalkers with "counter on Ajani"), because the copy of the card does not compile. The reader checked these cards by hand. Kit `B30` repairs it.

**Seen on the way, not parked.** The fact paths `.loyalty` and `.defense` show the printed number; the scripts state `.counter["loyalty"]` and `.counter["defense"]` instead.
