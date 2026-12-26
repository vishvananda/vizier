# Twenty-fifth wave of host B (W25)

26 December 2026 (UTC). Base: Landing 20 (`5dd8ec2656b`), kit `B33`, tasks `R027` and `B1061` to `B1103`.

| | |
|---|---|
| Cards | 484 accepted and 16 parked, of 500 |
| Cards that were parked before (`R027`) | 16: 16 pass now, 0 stay parked |
| New cards (`B1061` to `B1103`) | 484: 468 accepted, 16 parked (3.3 %) |
| Cases | 3,955, all pass on both boundaries |
| Cards of the half of host A | 268 |
| Cards without a support record | 0 |
| Reader | 3,957 of 3,974 first answers agree. The 17 differences are slips of the reader (a wrong count, step or turn) or points that nobody can derive from the script (a die, a shuffle, which of two equal lands pays); no fact was changed to agree with the engine |
| Read by the orchestrator | 3 to 8 cards of every new task, the note of every parked card, and an audit of 20 random cards with 178 cases (seed 25): 20 right, 0 wrong, 0 empty |
| Logged changes of facts after a run | 325, each with its rule |
| Cards decided by the orchestrator | 85, each with a written reason |

**What the blind reader found.** The reader objected to 27 cards whose scripts had passed on both boundaries and the check of the tool. 23 of them have further cases now, three have a changed case, and one (*Study Hall*) is parked. The most common gaps:

- Something that must happen "in response", while the trigger still waits on the stack (*Sentinel Tower*, *Thousand-Year Storm*).
- "One or more creatures deal combat damage to a player" with only one damaged player (*Kutzil, Malamet Exemplar*).
- A word that all objects of the case have in common ("permanents", but every one is a creature: *Gor Muldrak*; "artifact card", but no other card to choose).
- An amount or a price that another number of the case could also explain.

**Parked, new cards.**

| Card | What goes wrong | Kind |
|---|---|---|
| Brago's Favor | a cost reduction of one takes more | engine |
| Ajani, Sleeper Agent | a loyalty ability with no target stops | engine |
| Soul Partition | a spell after a cast with an added cost stops | engine |
| Interdict | an ability of a card in the hand counts as one of a permanent | engine |
| Regal Behemoth | mana of a triggered mana ability does not pay while casting | engine |
| Grakk the Pacifist | one creature that cannot attack stops the attack of the others | engine |
| Mr. House, President and CEO | only one die is rolled for several mana from treasures | engine |
| Mossbridge Troll | tapping creatures with a total power as a cost is refused | engine |
| Tandem Takedown | the damage of two pumped creatures is not their power | engine |
| Estrid's Invocation | the exile and return trigger of a copy stops | engine |
| Illicit Masquerade | up to one other target creature card refuses a legal card | engine |
| Unable to Scream | an enchanted face down creature can still be turned face up | engine |
| Yennett, Cryptic Sovereign | PlayerView export for player N at revision N InconsistentFact offer.library_so | engine |
| Bladecoil Serpent | a keyword for each two mana spent is gained without any | grammar |
| Study Hall | the casts of another commander are counted | grammar |
| Kitesail Larcenist | a subtype set together with its card type is lost | lowering |

**Seen on the way, not parked.**

- Three cards are not in this wave although they were cut for it: *Hexhaven Dueling Arena*, *Doc Aurlock, Grizzled Genius* and *Convergence of Dominion* need a helper card that kit `B33` does not have. They come with the next kit.
- "Roll two d12 and choose one result" (*Reckless Endeavor* and the other Endeavors): the answer that both boundaries take is the rolled number plus one. If a player sees these numbers, they are one too high.
- With three players, when all attackers are moved to a player without creatures (*Windshaper Planetar*), the player view still expects the empty block of the player who was attacked first, not of the new defending player (509.1a). It changes no result, because nobody could block.
- The engine never asks for the order of "enters tapped" and "enters untapped" (*Warp Speed*). No case depends on it.
- *Everything Comes to Dust*: whether a creature that convoked and left the battlefield still counts with its last creature types is an open question; no case depends on it.
- *Kíli* with an enduring story in the state block needs an object that enters before the story counts (702.195a); the cases do that.
- A `choice N` that a spell does not offer is ignored and not refused, and `controlled_since = current_turn` gives an error that does not name the value.

**Tool.** The writer guide has the answer forms of about 120 more cards. From the next kit on, the cut also finds helper cards for "becomes prepared", "plot" and abilities of cards in the graveyard. A new check exchanges the names of equal lands in the facts: ten cards had a fact that only the payment order of the tool decided, and they are repaired.
