# Third wave of host B (W03)

23 December 2026. Base `cc2a5f5c18` (first joint landing), kit `B05`, tasks `B042` to `B091`.

| | |
|---|---|
| Cards | 600: 587 accepted, 8 parked for the engine, 5 wait for the next kit |
| Cases | 1298, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 587 cards pass, 0 returned |
| Reader | 1,303 of 1,312 first answers agree. The nine differences are on six cards (1.0 %): seven times the result of a die or a coin, which nobody can derive, and two misreadings of the script. No expected fact changed because of them |
| Audit by the orchestrator | two or more cards of every task, every reworked card and every card with a changed or removed fact. No wrong expected fact |

**Parked for the engine, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`.

- *Riftstone Portal*, *Anger*, *Valor* (113.6b): "As long as this card is in your graveyard and you control a ..." never applies. Wonder, Filth and Brawn have the same text.
- *Renewal*: a search and then a delayed draw at the next upkeep gives `invalid_resolution_effect` at the answer of the search.
- *Nimble Trapfinder*: **withdrawn in W04.** The engine is right, the script had no answer for the order of two triggers.
- *Banner of Kinship* (614.12): it counts the creatures of the chosen type before the type is chosen and enters without counters.
- *Shrine of Burning Rage* (608.2h, 113.7a): damage equal to the counters on the sacrificed source ends with `engine fault: event_apply`.
- *Aurora Shifter* (707.9a): "becomes a copy of ..., except it has this ability and ...": the copy loses "this ability", so nothing triggers at the next combat.

**Wait for the next kit of host B:** Teferi's Sentinel, Moon-Eating Dog, Ruhan of the Fomori, Adherent of Hope, Doctor Doom. The cause is the tool or a missing helper card,
not the engine.

**Extended after the first reading.** 35 cards had right facts, but a printed part without a proof. They got a further or a stricter case, and a reader read them again.
Some were found by the readers, most by the audit and by new controls. The causes are now in the briefs, and most of them in the tool:

- one half of an "or": sorcery, planeswalker, artifact, attacking or blocking
- a scope: only the controller's or only the opponent's creature is tried, both hands have the same size
- a gained keyword ("becomes an artifact creature and gains flying"), an ordinal ("their second spell"), an exception of a copy
- "at random" with only one card to pick

**For host A, no parked card**

- One player controls two **modal** triggers that trigger at the same time (two Abiding Graces, two Energy Chambers): after the answer to the trigger order the player view
  stops with `InvalidObservation` at `TriggerOrder`. This is an engine fault (603.3b, 603.3c). One copy of each card works, so the cards are accepted. The script is
  `scenario-waves/b/W03/two-modal-triggers-abiding-grace.mtg`.
- Automatic payment chooses other lands on `native` than on `player-view`, so a later cast can be refused on one boundary only. No case of this wave depends on it.
- A yes/no question that has no meaning: Cabaretti Ascendancy and Fecund Greenshell ask it also when the card on top does not fit. The result is right.

**Corrected after the reading.** Two `covers` lines named cycling in a case without cycling: Grisly Survivor, Hekma Sentinels. The facts did not change.

**Checks of the whole wave.** All cases that can be reordered pass with their permanents in reverse order, except the parked ones. All cited rule numbers exist.

**Time and tokens.** 106 minutes from the first writer to the last verdict, with at most three writers and one reader. About 10.2 million tokens for the agents: 6.1 million
for the first round of writing, 0.4 million for the reworked cards and 3.7 million for the readers.
