# One more case for older cards of host B (W12-more)

24 December 2026 (UTC). A scan of all accepted cards of W00 to W11 for printed parts that no case shows. 219 cards got 239 new cases, and 37 older cases got a further fact or a
better rule number, so 245 cards are changed. Two cases are taken out.

**This folder is an ordinary wave.** `wave.jsonl` and `promote.txt` hold 248 cards of W00 to W09, which `pilot/landing32` promotes with their old cases. Each row names **all** cases of the card,
the old and the new ones, so a promotion replaces the list. `land.py` keeps the files that the record of a landed card names, also when one of its new cases fails (`4d45637af0`).
The 13 cases of `W04/more-cases.txt` are in these rows too: `pilot/landing32` does not name them, because they were in no wave folder. *Circular Logic* (W10) is changed in the
folder of its own wave.

| | |
|---|---|
| Cards | 245, all accepted again, and four more cards of the older list `W04/more-cases.txt` |
| New cases | 239, all pass on both boundaries with the project's runner, together with the older cases of these cards |
| Landing step in check-only mode | 249 cards with all their cases pass, 0 returned |
| Reader | 266 of 266 first answers agree |
| Audit by the orchestrator | every new and changed case read by hand |

**What the new cases show.** A menace creature refused with one blocker and blocked by two; an opponent's permanent, graveyard, spell or trigger event that must not count, with every
other property that the card asks for; "other" and "another"; "two or more" with exactly one; the second half of an "or"; "nontoken"; a declined payment of "you may pay. When you do"; the tap in an
activation cost; the refused kind of a spell for "you may cast ... as though it had flash"; the crew number.

**Taken out.** `set.SNC.cabaretti-ascendancy-land`, `set.BRO.sarinth-steelseeker-nonland`. Both answer a question that the rules do not ask: "if it's a land card, you may" with another card on top (608.2c). The engine asks for every
card (parked cause `if-it-is-a-kind-of-card-you-may-asks-for-every-card`), so these scripts would break with the repair. The support records on `pilot/landing32` still name them until
these rows are promoted. The rows in `W03` and `W07` are changed too.

**Cannot be shown on this base.** *Doctor Doom* (no Plan is admitted), *Chief of the Wilds* (no battle), "other" on *Old One Eye*, *Samut*, *Zagras*, *She-Hulk*, *Echoing Ruin* and *Maelstrom Pulse* (the result is the same
without the word). *Mul Daya Channelers* is one of the cards that `pilot/landing32` holds back; its row counts when the card compiles again.

**Tokens.** About 5 million for the agents, 3.4 million of them for writing.
