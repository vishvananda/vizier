# Fourth wave of host B (W04)

23 December 2026. Base `9d34800614` (W03, with the second joint landing), kits `B06` and `B07`, tasks `B092` to `B149`, and `R002` with five cards that W03 had parked.

| | |
|---|---|
| Cards | 701: 687 accepted, 14 parked (13 for the engine, the lowering or the grammar, 1 for the test harness) |
| Cases | 1,502, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 687 cards pass, 0 returned |
| Reader | 1,496 of 1,499 first answers agree. The 3 differences are on three cards (0.4 %), and all three were slips of the reader. No expected fact changed because of them |
| Audit by the orchestrator | two or more cards of every task, every reworked card and every card with a changed or removed fact. No wrong expected fact in the end |

**Correction to W03: *Nimble Trapfinder* is no engine fault.** Its script had no answer for the order of two triggers, so it ended before the draws. With the answer the
engine draws both cards. The card is in this wave. `scn run` now says so when the engine still waits for an answer, and `scn park` refuses such a case as an engine fault.

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`.

- **Tokens ignore "enter tapped"** (614.1d, 111.1), found with *False Floor*. **This hits verified cards.** Imposing Sovereign, Kismet and Orb of Dreams were run by hand: a creature token
  that enters under them is untapped. Same wording, not run: Frozen Aether, Urabrask the Hidden, Blind Obedience, Dauntless Dismantler, Loxodon Gatekeeper, Kinjalli's Sunwing,
  Spider-Woman, Stunning Savior; Root Maze for artifact tokens.
- **X is limited by the number of mana sources, without cost reductions** (601.2f), found with *Spectral Denial*. **This hits verified cards.** Blaze with two Goblin Electromancers and two
  Mountains: X = 3 costs {1}{R} and is refused, X = 2 is accepted and leaves a Mountain untapped.
- *Become the Avalanche*, *Master the Way* (608.2c): "Draw a card. ... equal to the number of cards in your hand" counts the hand before the draw of the same spell. One cause, two cards.
- *Feast of Worms*, *Court of Bounty* (608.2d), player view only: a choice on resolution stops the export with `Graph(IncompleteKnowledge)`, kind `LibrarySelection`. Native passes.
- *Rise to Glory* (303.4f): an Aura that returns from the graveyard never asks what it enchants and stays there.
- *Flaxen Intruder* (603.12): "you may sacrifice it. When you do, ..." gives `engine fault: program_evaluation`, like Shrine of Burning Rage in W03: the source is gone before the second trigger is made.
- *Supply // Demand*, player view only: automatic payment of the right half, like Cut // Ribbons in W01. Paid by hand it works.
- *Thermal Flux* (603.7a), lowering: a modal spell with one more paragraph after its modes loses the delayed "draw a card at the beginning of the next turn's upkeep".
- *Treetop Defense* (802.4): with two defending players the engine asks for one declaration of blockers, and the player view refuses it.
- *Thassa's Intervention* (118.12a): "unless its controller pays twice {X}" ends with `invalid_resolution_effect`.
- *Wild Shape* (205.1a), grammar: "becomes that creature type" adds the type and does not replace the old ones.
- *Omen*, harness: "put them back in any order. You may shuffle." After the answer to the order no line reaches the optional shuffle. Ponder of host A has the same text.

`scenario-waves/b/parked/` holds three cards of W05 already: *Urza's Ruinous Blast* (205.4e: a legendary sorcery can be cast without a legendary creature or planeswalker of your own; no verified
card has this rule yet), *The Night of the Doctor* and *Demonic Bargain* (the same `Graph(IncompleteKnowledge)` as Feast of Worms, so four cards in one group).

**For host A, no parked card**

- The test harness gives every permanent of the state block the time stamp 1 (`crates/vizier-compliance/src/fixture.rs:846`). "Entered this turn" is therefore true for all of them in the opening
  turn, also with `controlled_since = before_current_turn`. Older cases to look at: Chaos Lord, Octomancer, Drownyard Behemoth, Serpent Specialist, Brave Brawler, Volcanic Villain, Aerial Doombot,
  Viv Vision.

**More cases for landed cards.** 13 new cases for seven verified cards of W00 to W02 whose scripts left a printed part open: Vrock, Aerith, Case of the Ransacked Lab, Herald of Slaanesh,
Cryptothrall, Alphinaud Leveilleur, Madame Masque. They are listed in `more-cases.txt` and **not** in `wave.jsonl`, because `land.py` takes the landed files of a card away when it returns it.
They pass on both boundaries with the project's runner. The landing only has to add them to the records of these cards.

**Extended after the first reading.** About 80 cards had right facts, but a printed part without a proof. They got a further or a stricter case, and a reader read them again. The most frequent causes:

- a group with a property ("each creature you control with a counter on it"): no creature without the property, or none of the opponent
- a printed list ("a Cleric, Rogue, Warrior, or Wizard"): one part is never tried
- a refused case that was refused for another reason than the card, seen only when its legal partner failed too

**Checks of the whole wave.** All cases that can be reordered pass with their permanents in reverse order, except the parked ones. All cited rule numbers exist. All cases ran a second time
with the next kit (`B07`): no difference.

**Time and tokens.** 119 minutes from the first writer to the last verdict, with at most three writers and one reader; the writers of W05 started during this time. About 12.1 million
tokens for the agents: 7.0 million for the first round of writing, 1.2 million for the reworked cards and 3.9 million for the readers.
