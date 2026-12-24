# Twelfth wave of host B (W12)

24 December 2026 (UTC). Base `82d486fbef` (W11, with the landing `9021ca1320`), kits `B14` (tasks `B563` to `B568`) and `B15` (task `B569`).

| | |
|---|---|
| Cards | 72, all accepted |
| Cases | 206, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 72 cards pass, 0 returned |
| Reader | 206 of 206 first answers agree |
| Audit by the orchestrator | every card read by hand, every fact that was changed or removed too |

**The cards.** 68 cards had one case from before the scenario kit that proves too little: it is only a refusal, or it has the same result when the card has no text.
They have new cases with names of their own; the old cases are not changed and stay in the tree. Four cards could not be scripted before, because a card that they name was
missing or because of a fault of the kit: *Crown of Empires*, *Compleat Devotion*, *Liu Bei, Lord of Shu*, *Transguild Courier*.

**Not shown.** *Liu Bei*: the half of the condition with *Guan Yu, Sainted Warrior*, who is not admitted on this base.

**For host A, no parked card.** *Goblin Rock Sled* ("doesn't untap during your untap step if it attacked during your last turn"): after two turns of the same player in a row
(500.7) the Sled that attacked in the first of them stays tapped in the untap step after the second, in which it did not attack (502.3). `LastTurnOf` seems to look at the wrong turn.
Ordinary turns are right, and the accepted cases use only those.

**Kit.** The blank copy of a card that "is all colors" keeps its colors now (604.3), and `land.py` keeps the files of a landed card when a new case of it fails.

**Time and tokens.** 24 minutes from the first script to the last verdict. About 1.5 million tokens for the agents.
