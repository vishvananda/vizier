# Eleventh wave of host B (W11)

23 December 2026. Base `5eed4a3838` (W10, with the landing `9021ca1320`), kit `B13`, tasks `B498` to `B562`.

| | |
|---|---|
| Cards | 780: 761 accepted, 19 parked |
| Cases | 2,092, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 761 cards pass, 0 returned |
| Reader | 2,136 of 2,140 first answers agree. The four differences are in three cards (Stadium Headliner, Varis, Hearthhull): two are the reader's own error, one is the number of a token that the script gave and that is repaired |
| Audit by the orchestrator | every card of every task read by hand, every reworked card and every card with a changed or removed fact |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`.

- **A choice inside "if" or "if you do" after another step cannot be answered** (603.5, 608.2c): *Search for Azcanta* ("surveil 1. Then if you have seven or more cards in your graveyard, you may transform"), *Gitaxian Anatomist* ("you may tap it. If you do, proliferate"). The engine holds a decision, and every answer gives `no pending object choice`.
- **"Transform NAME" on the front face of a modal double-faced card changes nothing** (701.27a, 712.3): *King T'Challa*, *Monica Rambeau*. The cost is paid, the ability resolves, the front face stays.
- **"Support 2. Untap each creature you control with a +1/+1 counter on it" takes its creatures before the support** (608.2c): *Unity of Purpose*. A creature that got its first counter from the same spell stays tapped.
- **"Tap or untap target creature" as a spliced text stops with `engine fault: program_evaluation`** (702.47a): *Psychic Puppetry* on *Reach Through Mists*.
- **"Enters or leaves: return another target creature card" accepts the dead card itself** (400.7e): *Deadwood Treefolk*.
- **"You may mill two cards" is offered with one card in the library** (701.17b): *Mineshaft Spider*.
- **"Whenever an opponent draws their second card each turn" never triggers from the graveyard** (603.2): *Dogged Detective*. The AST is right.
- **Scry inside an "if" stops the player view with `Checkpoint(RevealedDraw)`** (701.22a): *Rabbit Response*. Native passes.
- **The player-view export stops with `Graph(IncompleteKnowledge)`** at a choice after hidden cards moved: *Planewide Celebration*, *Prismari Command*, *Blanchwood Prowler*, *Fallaji Archaeologist*, *Tomakul Scrapsmith*, *Larval Scoutlander* (only after a Lander token). Native passes. Known cause (*Feast of Worms*, W04).
- **Known causes:** *Parcelbeast* ("if it's a land card, you may" asks for every card, like *Sidequest: Catch a Fish*); *Tiger-Tribe Hunter* and *Ziatora, the Incinerator* (exactly one creature to sacrifice, then the reflexive trigger takes no target).

**For host A, no parked card**

- "Sacrifice two artifacts" as one cost triggers "whenever one or more permanents you control leave the battlefield" twice (603.2c): *Nefarious Imp* with *The Gold Saucer*, on both boundaries. The case uses an Earthquake, which triggers it once.
- Automatic payment stops the player view for a prepared copy with {X}{X}{U} (*Jadzi, Steward of Fate*, `InvalidInFlightChoices`) and for a second prepared copy one turn later (*Inspired Skypainter*, `IncompleteKnowledge`). Payment by hand works.
- Two or three copies of *Etherwrought Page* that trigger in the same upkeep stop the player view at the choice of their order with `Graph(InvalidObservation)`.
- *Cloister Gargoyle*: the scry of the first room of *Lost Mine of Phandelver* could not be answered there. *Varis, Silverymoon Ranger* answers it with `= []` after `hold` and the passes, so this is a matter of the script.

**Extended after the first reading or by a scan.** 0 cards had right facts, but a printed part without a proof: most of them a ward that is paid with exactly its number, a station level one counter too low, a menace creature that two creatures block, or a graveyard of the opponent that must not count. They
got a further case, and those that had been read were read again.

**Checks of the whole wave.** All cases that can be reordered pass with their permanents in reverse order, except the parked ones. All cited rule numbers exist.

**Time and tokens.** 125 minutes from the first writer to the last verdict, with at most five writers and two readers. About 16.1 million tokens for the agents: 9.85 million for the first round of
writing, 1.3 million for the reworked cards and 4.9 million for the readers.
