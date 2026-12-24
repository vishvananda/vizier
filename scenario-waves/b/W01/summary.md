# First wave of host B (W01)

22 December 2026. Base `45313e2fe8` (batch 31), kit `B03`, tasks `B002` to `B011`.

| | |
|---|---|
| Cards | 120: 118 accepted, 2 parked |
| Cases | 278, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 118 cards pass, 0 returned |
| Reader | 282 of 287 first answers agree. The five differences were settled by the rules, and no expected fact changed because of them |
| Audit by the orchestrator | all 120 cards read, no wrong expected fact |
| Facts changed after a first run | 17 facts in 13 cases, each with a rule. 20 facts were removed, most of them about creatures that had died |
| Decided by the orchestrator | 23 cards (19 %). The plan allows 5 %, see below |

**Parked, both confirmed by hand**

- *Malcolm, Keen-Eyed Navigator*: makes one Treasure for each point of damage. The card says one for each opponent dealt damage. 2 damage makes 2 Treasures,
  4 damage makes 4, on both boundaries. The AST takes the amount from `EventAmount`. Ruling of 10 November 2020: "A single Treasure for you."
- *Cut // Ribbons*: Ribbons cast from the graveyard is legal on the native boundary. PlayerView refuses the automatic payment with
  `recipient payment cursor validation: InvalidInFlightChoices`, for X = 1 and X = 3. The seven other aftermath cards of the wave have no X and pass.

**Extended after the first round.** 13 cards had right facts, but a printed part without a proof. A second writer added it, and a fresh reader read the cards.
The readers found four of the 13, which the audit had missed. The causes, now in the briefs:

- an "or" with only one half shown (Laurine, Villainous Hideout, Astrid Peth)
- "partner with" without the search or without the named card (Alphinaud, Jenny Flint, Proud Mentor, Impetuous Protege)
- the "if" of a trigger never shown as false (Cresting Mosasaurus, Scorpion)
- a missing counter on a creature that had died, which shows nothing (Cazur)
- an effect on several permanents shown only on the card itself (Anara), a search that finds nothing (Radioactive Spider), an ability of a token and a
  creature without a counter (Alharu)

**Why 23 cards came to the orchestrator.** 11 only because a fact was removed after a run, 2 as the sample of changed facts, 5 for a limit that the depth rule does
not require, 5 for a real difference. The reader brief was made narrower during the wave.

**Known limits that no case shows.** Scorpion: that the end step of the opponent does nothing. Alphinaud, Jenny Flint, Laurine and Chakram Retriever: their
partners are not verified cards, so only the shuffle is shown. The token colour of nine cards was checked by hand with the engine and is right.

**Time and tokens.** 30 minutes from the first writer to the last verdict, with at most three writers and one reader. About 2.64 million tokens for the agents: 1.27
million for the first round of writing, 0.32 million for the extensions and 1.06 million for the readers. No new build.

**For host A.** The engine answers `cannot_pay` also when a limit of an ability refuses it: "once each turn", "only once", "only during your turn", and
sacrifice of "another" creature. The refusals are right, the reason is not.
