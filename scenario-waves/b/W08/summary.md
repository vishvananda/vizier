# Eighth wave of host B (W08)

23 December 2026. Base `189fe07f77` (W07, with the landing `9021ca1320`), kit `B10`, tasks `B324` to `B381`.

| | |
|---|---|
| Cards | 696: 685 accepted, 11 parked |
| Cases | 1,553, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 685 cards pass, 0 returned |
| Reader | 1,557 of 1,563 first answers agree. Four of the other six are coin flips, whose result a reader cannot derive (*Goblin Bangchuckers*, *Tavern Swindler*). In one the script had stopped at a question (*Stella Lee, Wild Card*, corrected and read again), and one stated fact was wrong: a graveyard for the spell that had just won the game (*Coalition Victory*, 104.1, removed). |
| Audit by the orchestrator | every card of every task read by hand, every reworked card and every card with a changed or removed fact |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`.

- **An activation cost "{3}, {T} or {R}, {T}" takes only the color** (602.2b, 107.4e): *Granite Shard*, *Pearl Shard*, *Crystal Shard*. With three colorless mana the activation is refused, with the color it works. For spells the
  engine tries both halves (*Flame Javelin*). Same cause, cards of host A: *Skeleton Shard*, *Heartwood Shard*.
- **"If that creature would die this turn, exile it instead" in an activated ability** (614.1): *Nine-Ringed Bo* stops with `engine fault: unsupported_trigger_effect`.
- **"Counter target spell unless its controller pays {2}" as one mode of an activated ability** (118.12a): *Disciple of the Ring* stops with the same fault text when that mode resolves, whether the player pays or not. The other three modes pass.
- **`engine fault: event_apply` when an artifact that was sacrificed as the cost deals damage equal to its own counters** (608.2h, 113.7a): *Magma Mine*. Same cause as *Shrine of Burning Rage* (W02). *Ravenous Amulet* ("loses life") passes.
- **"Look at the top card. If it's a land card, you may reveal it" asks also for a card of another kind** (608.2c): *The Biblioplex*, *Bucolic Ranch*. Same cause as *Risen Reef*, *Traveling Botanist* and *Archghoul of Thraben* of host A.
  After the repair these accepted cases of host B have one answer line too many: `cabaretti-ascendancy-land` (W03), `fecund-greenshell` (W03), `sarinth-steelseeker` and `-nonland` (W07).
- **A commander that would go to its owner's hand or library is never asked for the command zone** (903.9b): *Sanctum of Eternity*. After the repair `sanctum-of-eternity`, `sanctum-of-eternity-my-turn` and the older `set.C14.thunderfoot-baloth`
  need the answer "no".

**Not published, a limit of the test runner.** *Bebop & Rocksteady* ("sacrifice a permanent unless you discard a card"): after the player declines the discard, the engine asks for the sacrifice, and the script language has no line that answers.
*Crown of Empires* needs *Throne of Empires* beside it, which kit `B10` does not have; it follows in the next wave.

**For host A, no parked card**

- Automatic payment differs between the two boundaries. Three *Jund Panorama* and three Plains, "{1}, {T}, Sacrifice this land": for the {1} native taps a Plains, PlayerView taps another Panorama. Both are legal, but the same script ends differently.
- *Magus of the Order*, "sacrifice this creature and another green creature", with the Magus named as the other one: native refuses it, PlayerView answers `UNSUPPORTED: PlayerView autotap has no payment`.

**Extended after the first reading or by a scan.** Twenty-two short lists of cards had right facts, but a printed part without a proof. They got a further or a stricter case, and those that had been read were read again. `scn check` of the next kits
asks for three more parts itself: the {T} in a cost, "This ability triggers only once each turn", and "two **other** target creatures". `scn run` now also names a passing script that ends at a question nobody answers. A scan of all waves for this
found three accepted cases of that kind; their facts are right.

**Checks of the whole wave.** All cases that can be reordered pass with their permanents in reverse order, except the parked ones. All cited rule numbers exist.

**Time and tokens.** 161 minutes from the first writer to the last verdict, with at most three writers and one reader. About 13.1 million tokens for the agents: 7.5 million for the first round of
writing, 1.7 million for the reworked cards and 3.9 million for the readers.
