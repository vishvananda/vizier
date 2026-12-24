# One more case for cards that search a library (W20)

24 December 2026 (UTC). Base: W19 on `ee96bab0ece` (batch 33), kit `B27`, tasks `B826` to `B852`. These are finished cards of host B whose text searches for a kind of card ("a basic land card", "a Dragon card"). Their cases named the right card, so a search for any card would have passed too.

**This folder is an ordinary wave.** Each row of `wave.jsonl` names **all** cases of the card, the old and the new ones, so a promotion replaces the list. The old cases are not changed.

| | |
|---|---|
| Cards | 248, all accepted again |
| New cases | 266. With the older cases of these cards 777 cases, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 248 cards pass, 0 returned |
| Reader | read all 331 new cases (with those of the 61 cards that wait, see below): each first answer agrees |
| Earlier answers | the older cases were not read again: the blind answers from their own waves were taken over where script and facts have the same hash, and the tool compared them again. The verdict of the reader is new for each card and covers all its cases |
| Audit by the orchestrator | the new scripts come from a generator and from the hand of the orchestrator; every changed or removed fact was compared with the printed text |

**What the new cases show.** The library holds only cards that do not fit, each of them missing one part of the text where the kit has such a card. The search finds nothing, so the script has no answer for it, and the shuffle still counts. If one card fitted, the engine would ask and the script would stop. The form with a number (`choice 0 = 1`) that earlier waves used for this is not safe: in a search for a kind of card the numbers do not always follow the alphabet.

**What the blind reader found.** The reader objected to 11 cards, and 10 of them have a further case now. The most common gap: "the number of lands you control" with a player who controls only lands, so that "permanents you control" would pass too (*Beseech the Queen*, *Boundless Realms*, *Harvest Season*, *Tend the Sprigs*, *Path to the Festival*). *Karametra, God of Harvests* had no permanent with a mana symbol of another color, *Oswald Fiddlebender* always sacrificed an artifact with mana value 1, and *Phantom Carriage* had no card with disturb. *The Masters of Evil* finds a Plan card now.

**Without a new case.**

- *Stonehewer Giant*: the engine asks for the creature that gets the Equipment, also when the search found no Equipment (701.23a). The case waits for a repair.
- *Brainspoil*: the limit of its search is in the reminder text only.
- *Cultivate*, *Troop of Ponies*: an older case of each fails on both boundaries since batch 33 (`set.MSC.cultivate`, `set.HOB.troop-of-ponies`). They are not in this wave.

**Waiting.** 61 more cards (W13 15, W14 39, W15 7) have 65 new cases, which passed the same steps. Their older cases are not on `main` yet, so they come with a later wave.

**Seen on the way, not parked.** The player view finds no payment when {G/P} in the cost of *Birthing Pod* can be paid only with 2 life ("autotap has no payment"). The same script passes on the native boundary.

**Parked list.** This wave does not change it.

**Tokens.** About 1.7 million for the agents, all for reading.
