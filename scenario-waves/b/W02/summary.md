# Second wave of host B (W02)

22 December 2026 (23 December UTC). Base `45313e2fe8` (batch 31), kit `B04`, tasks `B012` to `B041`.

| | |
|---|---|
| Cards | 360: 359 accepted, 1 parked |
| Cases | 648, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 359 cards pass, 0 returned |
| Reader | 655 of 661 first answers agree. The six differences (6 cards, 1.7 %) are slips in the answer files or a different way to write the same fact. No expected fact changed because of them |
| Audit by the orchestrator | about 135 cards read, among them two random cards of nearly every task and every card with a changed or removed fact. No wrong expected fact |
| Decided by the orchestrator | 27 cards: the 6 with a difference, 20 only because facts were changed or removed after a run, 1 for a limit that the depth rule does not require |

**Parked, confirmed by hand**

- *Love Song of Night and Day*: a read ahead Saga that is cast and enters at a chapter with a target (I or III). The engine asks for the target and then refuses
  every answer with `no_pending_command`, on both boundaries (13 forms tried). A player would be stuck in a real game. Chapter II, without a target, works.
  A targeted chapter also works if it comes with the draw step, or if the Saga enters through Eureka (`foundation/saga/read-ahead-final-entry`).

**Extended after the first round.** 32 cards had right facts, but a printed part without a proof. They got one more case or a stricter one, and a reader read them again.
Nearly all were found by the audit, not by the tool or the readers. The causes, now in the briefs:

- "up to N" without a case with fewer, or without a refused case with N + 1 (Truce, Gird for Battle)
- a cost reducer without a proof that other spells cost their full price (three Medallions, Etherium Sculptor, Case of the Ransacked Lab)
- strive with only two targets, which a flat extra cost would also pass (Desperate Stand)
- "all Sliver creatures", "creatures with a counter", "as long as": no creature or player without it (three Slivers, Sphere Grid, Fíli)
- a Case that is never shown unsolved (three Cases), a Lair that could have returned another Lair (three Lairs)
- a fact that depended on which land automatic payment taps (Spider-Woman). All cases of W00, W01 and W02 that can be reordered pass with their permanents in
  reverse order, so no other case depends on that

**Corrected after the reading.** Three `covers` lines named a wrong rule: Sphere of Truth, Kiku's Shadow, Tocatli Honor Guard. The facts did not change.

**Known limits that no case shows.** Nothic: which number was rolled. The seeds 5, 16 and 694 give the three rows of the table, the borders 9/10 and 19/20 are
not shown. A search for "up to X" lands (Sporocyst): the engine never offers more, so a refusal cannot be written.

**Time and tokens.** 56 minutes from the first writer to the last verdict, with at most three writers and one reader. About 5.8 million tokens for the agents: 3.1
million for the first round of writing, 0.2 million for the extensions in two return rounds and 2.4 million for the readers. No new build.

**For host A, no faults of play**

- "The rest on the bottom in any order" has two opposite conventions: with one card to the hand the first named card is the lowest, in the general form it is the
  highest. Neither prompt says which end is meant.
- Automatic payment can tap the permanent whose ability is being paid. For the {4}{W}{U} of Ojutai Monument with two other Monuments' mana floating, native taps four
  Wastes, PlayerView taps three Wastes and the Monument itself, which then cannot attack. Both payments are legal.
- `attack` without `hold` and then `block`, and with Lure a cast without `hold`, are reported as "ENGINE FAULT". They are errors of the script.
- `cannot_pay` is also the reason when an activation limit or sorcery timing refuses.
