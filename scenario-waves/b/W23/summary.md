# Twenty-third wave of host B (W23)

26 December 2026 (UTC). Base: Landing 15 (`a07b92d1dc6`), kit `B30`, tasks `R025` and `B953` to `B1011`.

| | |
|---|---|
| Cards | 684 accepted and 28 parked, of 712 |
| Cards that were parked before (`R025`) | 4: 4 pass now, 0 stay parked |
| New cards (`B953` to `B1011`) | 708: 680 accepted, 28 parked (4.0 %) |
| Cases | 3,748, all pass on both boundaries |
| Cards of the half of host A | 466 |
| Cards without a support record | 0 |
| Reader | 3,724 of 3,749 first answers agree. The 25 differences are slips of the reader (a wrong count or turn, the name of a token, the notation) or results of a die, a shuffle or a random choice that nobody can derive; no fact was changed to agree with the engine |
| Read by the orchestrator | 3 to 9 cards of every new task, the note of every parked card, and an audit of 20 random cards with 120 cases (seed 23): 20 right, 0 wrong, 0 empty |
| Logged changes of facts after a run | 134, each with its rule |
| Cards decided by the orchestrator | 72, each with a written reason |

**What the blind reader found.** The reader objected to 47 cards whose scripts had passed on both boundaries and the check of the tool. 42 of them have further cases now and four have a changed case. One was accepted as it was, with a written reason. The most common gaps:

- Two printed numbers that are equal in the case, so that the script does not show which one the card uses (power and toughness, mana value and power).
- "You may" that is never declined, and "up to" that is always used with the maximum.
- A printed word of a target or a trigger that no case refuses or leaves out: "another", "nontoken", "noncreature", "an opponent controls".
- "This turn" and "until end of turn" with no case that goes on into a later turn.

**Parked, new cards.**

| Card | What goes wrong | Kind |
|---|---|---|
| Owlbear Cub | a chosen card of the library does not enter attacking | engine |
| Tayam, Luminous Enigma | a creature that enters with a vigilance counter stops | engine |
| Furious Forebear | a graveyard ability sees its own creature die | engine |
| Vexing Bauble | a spell cast without mana is not countered | engine |
| Rite of Renewal | an empty set of cards does not shuffle the library | engine |
| Intervention Pact | choosing the source for a delayed prevention stops | engine |
| Nest of Scarabs | counters put by wither damage trigger nothing | engine |
| Random Encounter | creatures put onto the battlefield get no haste and no delayed return | engine |
| Sparkshaper Visionary | damage removes loyalty from a planeswalker that is only a creature | engine |
| Whispering Madness | the creature chosen for cipher is refused | engine |
| Obsidian Order Operative | the mode of a triggered ability is not seen as chosen | engine |
| Seven of Nine | the mode of a triggered ability is not seen as chosen | engine |
| Archelos, Lagoon Mystic | the order of two enters tapped or untapped effects is never asked | engine |
| The Wandering Minstrel | the order of two enters tapped or untapped effects is never asked | engine |
| Impulsive Maneuvers | two prevention effects for two attackers stop | engine |
| Abundance | two replaced draws are asked before the first is carried out | engine |
| Pavel Chekov, First Posting | two replaced draws are asked before the first is carried out | engine |
| Sages of the Anima | two replaced draws are asked before the first is carried out | engine |
| Sunbird's Invocation | PlayerView export for player N at revision N InconsistentFact offer.library_so | engine |
| Kotose, the Silent Spider | a play permission leaves out the targeted card | grammar |
| Face Yourself | an if clause in the ability of a token is checked only at resolution | grammar |
| Lurking Jackals | becomes a creature is read as in addition to its types | grammar |
| Defiant Vanguard | blocked creature and blocking creature are exchanged | grammar |
| Fyndhorn Druid | blocked creature and blocking creature are exchanged | grammar |
| Fervent Mastery | up to n cards is read as as many as possible | grammar |
| Reap Intellect | up to n cards is read as as many as possible | grammar |
| Evangelize | buyback of a spell with a target chosen by an opponent has no form | harness |
| Dearly Departed | enters with a counter from the graveyard does nothing | lowering |

**Seen on the way, not parked.**

- *Chance for Glory* and *Nexus of Fate*: the automatic payment stops with `IncompleteKnowledge`; the scripts pay by hand.
- *Vivi Ornitier* and *Selvala, Heart of the Wilds*: an explicit activation "in any combination" makes one color only. The automatic payment mixes the colors.
- *Rashmi*, *Quest for the Holy Relic*: the engine asks for an object even when the answer can change nothing.
- *Monstrous Vortex*: the power of a Vehicle spell seems not to be readable (rule 208.3). No case states it.
- Nine accepted cards have no row in the card lists of `fixtures/cards` yet (*Nivea, Beloved Battlemage* and the Attractions *Bounce Chamber*, *Bumper Cars*, *Clown Extruder*, *Foam Weapons Kiosk*, *Hall of Mirrors*, *Kiddie Coaster*, *Merry-Go-Round*, *Spinny Ride*). Their own cases need that row in the official run. No other case of this wave uses a card without a row.

**Tool.** The writer guide has the answer forms of about 80 more cards. Two repairs take effect with kit `B31`: the rule `C3-action` ignores lines of payment, and `scn helper` prints the whole text of a card.
