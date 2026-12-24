# The released parked cards of host A (W12-more)

24 December 2026. Base `303910f7f3`, kit `K14`, tasks of all earlier waves (`A009` to `A561`).

| | |
|---|---|
| Cards | 80 accepted. 78 of the 126 parked cards of host A pass on the new base, and 2 cards waited for a helper card that the kit has now |
| Still parked | 48 cards: 7 stop only in the player view or get further natively, 11 stop with an engine fault, 15 give a wrong result, 7 have a legal action refused, 3 are grammar, 5 cannot be shown by the runner or the pack |
| Cases | 223, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 94 of 96 first answers of cards agree. The other two: the seeds of *Component Pouch* (706.3), and the order number after the scry of Opt in *Contagious Vorrac* (701.22a) |
| Audit by the lead | 10 cards, chosen at random. The result was predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 16 cards, because a fact was removed or changed after a run, or because a die roll cannot be derived. Each one was derived again by hand |

**What was wrong in the old notes.** In 19 cards the engine had no fault, or the old fault was gone and the script was not complete:

- *Insidious Dreams*, *Loam Larva*, *Campus Guide*: the order number of the library goes up twice, once for the shuffle and once for the found cards on top. The first expected number was wrong.
- *Component Pouch*, *Overwhelming Encounter*, *Swarming Goblins*: a `seed` can fix the die, so each row of the table has a case now.
- *Dovin's Automaton*, *Charging War Boar*, *Nissa Revane*, *Asmoranomardicadaistinaculdacar*: the kit has the needed Dovin, Domri, Nissa's Chosen and The Underworld Cookbook now.
- The other scripts lacked a line for a choice, a target or a mode that the old engine did not ask for.

**Extended after a reading.** A printed part had no proof, and a further or a stricter case shows it: Brawn (no Forest; on the battlefield), Wonder (on the battlefield with an Island), Filth (no Swamp; on the battlefield), Primal Command
(both shuffles), Karn's Temporal Sundering (the target opponent takes the turn), Dance of the Dead (the Aura is gone before its trigger resolves), Kolvori (the rest goes to the bottom; other kinds of permanents do not count), Mercurial
Spelldancer (a new target for the copy).

**Known gaps in accepted cards**

- *Tooth and Nail*: the search mode is only shown together with the other mode.
- *Killmonger*: no case shows that it cannot be the sacrifice for its own ability.
- *Gorilla War Cry*: the refusal after the blockers are declared is not shown.
- Not shown, named in the verdicts: a target of the wrong kind for some spells, the end of most effects "until end of turn", and choosing no target for "up to one".

**The 48 cards that still fail** are in `scenario-waves/a/parked/`, one file for each kind of fault. *Hordewing Skaab* is among them: the new compiler refuses the card.

**A regression of the base.** `set.SOS.emeritus-of-conflict`, `-three` and `set.SOS.emeritus-of-ideation-attack` of W11 fail on the player view with a large pack (automatic payment of a prepared copy, `IncompleteKnowledge`). The scripts are
right and were not changed. The landing of batch 32 repairs the payment (`9e1c303c7a`).

**Time and tokens.** 72 minutes from the first writer to the last verdict, beside wave 13, with at most three agents. About 1.2 million tokens for the agents: 0.6 million for the writers, 0.6 million for the readers.
