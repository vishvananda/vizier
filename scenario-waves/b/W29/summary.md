# Twenty-ninth wave of host B (W29)

26 December 2026 (UTC). Base: the preview branch with Landings 24 to 33 (`cdc3e63f953`), kit `B37F`, tasks `B1127` to `B1138`.

| | |
|---|---|
| Cards | 128 accepted, 2 parked, of 130 |
| Where they come from | the new cards of Landings 24, 25 and 26 |
| Cases | 1126 new ones, all pass on both boundaries |
| Reader | 1122 of 1126 first answers agree. The other four: a bonus that the reader overlooked, and three die rolls that the reader had to guess |
| Read by the orchestrator | 20 random cards (seed 29): 20 right, 0 wrong, 0 empty. Also every changed case of the cards that it decided |
| Logged changes of facts after a run | 74, each with its rule |
| Cards decided by the orchestrator | 26, each with a written reason |

**The wave can land before Landings 27 to 33.** No case uses a card that lowers only in one of those landings.

**Parked.**

| Card | What goes wrong | Kind |
|---|---|---|
| Tamiyo, Collector of Tales | a card of the opponent that makes the controller of Tamiyo discard (*Raven's Crime*) asks for a card and then stops with `empty_event_transaction`. By the text the controller does not discard. The own *Raven's Crime* and *Liliana's Specter* of the opponent work | engine, both |
| Katara, Water Tribe's Hope | waterbend {X}: tapped artifacts and creatures never count for the cost (701.67a), only mana does. X = 4 with two mana and two creatures is refused (`chosen X is not payable`) | engine, both |

**One gap that nobody can close yet.** *Silver Surfer, Galactus's Herald* searches for a card named Galactus, Devourer of Worlds, and that card is not supported. The cases show the search, the choice not to search and the shuffle, but not that the card is found.

**Automatic payment is not the same on the two boundaries.** With a Forest and four Islands, the flashback cost {2}{U} of *Think Twice* taps three Islands on the native boundary, and the Forest on the player view. No rule says which land pays, but a green spell after it is then legal on one boundary only. The case casts the green spell first.

**What the blind readers found.** They objected to seven cards that had passed on both boundaries and the check of the tool. All seven have new cases now, and were read again:

- *Curse of Surveillance*: every Aura on the player was a Curse, so "for each Curse" was not shown. *Captain Benjamin Sisko*: every spell had modes and every creature was an Officer.
- *Thundermane Dragon*: no creature card lay under the top card of the library. *The Eighth Doctor*: that a land and a spell share the one permission of the turn was not shown.
- *Yasharn, Implacable Earth*: no nonbasic Forest was refused. *Alex Wilder, Runaway*: no card in the graveyard of the opponent was offered for escape.
- *Serpent's Soul-Jar*: the refused second creature spell had no mana either, so the refusal had two reasons.

The orchestrator closed more gaps after its own checks:

- *Virtus's Maneuver*, *Regna's Sanction*: a player who can do nothing that the text asks for. *Karn's Sylex*: the activation in the turn of the opponent.
- *Tunnel Ignus*: a fact depended on the card that is drawn after a shuffle. *Steel Hellkite*, *The Caretaker*: a fact named one of several equal lands.

A new check runs the script without its last line and compares the mana that is left with the cost of the refused spell. It found one case with two reasons (the *Soul-Jar* above) and no other.

**The earlier waves on the preview.** W27 (403 cases) and W28 (516) ran again on this base and all pass.

151 cards are on the parked list now. 100 of the older ones come as a wave of their own, because the preview repairs what stopped them. *Imperial Mask*, *Lens of Clarity*, *Patchplate Resolute*, *Pious Kitsune* and *Teferi's Contingency* pass too, but stay on the list as before: they have no support record, or no case can show their main part.
