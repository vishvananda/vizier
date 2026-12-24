# Fifth wave of host B (W05)

23 December 2026. Base `f110b27fb0` (W04, with the landing `9021ca1320`), kit `B07`, tasks `B150` to `B207`.

| | |
|---|---|
| Cards | 696: 676 accepted, 20 parked |
| Cases | 2,025, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 676 cards pass, 0 returned |
| Reader | 2,028 of 2,032 first answers agree. The 4 differences are on two cards: one slip of the reader (*Ixidor, Reality Sculptor*) and one reading of how a search changes the library order (*Master Piandao*). No expected fact changed because of them. |
| Audit by the orchestrator | five or more cards of every task, every reworked card and every card with a changed or removed fact |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`. One cause often hits several cards.

- **Tokens never get their "At the beginning of ..." triggers** (603.2b, 111.4): *Rekindling Phoenix*, *Relic Robber*, *Rite of Belzenlok*. Copy tokens too: *Compy Swarm* and its copy give one trigger at the
  end step, not two. A creature that was cast does trigger, and other triggers of tokens work (landfall, "when this token dies").
- **A count of objects in a zone is taken at the start of the resolution** (608.2c): *Iymrith, Desert Doom* (hand), *Doctor Doom, Unrivaled* (library), and *Become the Avalanche* and *Master the Way* of W04. A life
  total is read late and right.
- **`Graph(IncompleteKnowledge)`, player view only** (608.2d): *The Night of the Doctor*, *Demonic Bargain*, *Secret Salvage*, *Synth Eradicator*, *Reno and Rude*, with *Feast of Worms* and *Court of Bounty* of W04. A choice in the
  resolution after cards went into exile stops the export. Native plays all of them.
- **A spell with "for each opponent, ... up to one target ... that player controls" cannot be cast** (601.2c): *Windgrace's Judgment*, *Bilbo's Burglaring*, *Mass Mutiny*. The same count works in a trigger (Juvenile Mist Dragon).
- **"When you draw your second (third) card" does not trigger in the graveyard** (113.6, 603.2): *Wolfbat*, *Sneaky Snacker*. On the battlefield the same trigger works.
- **"Whenever the fourth spell of a turn is cast" counts the spells of one player** (603.2): *Erayo, Soratami Ascendant*.
- **`engine fault: event_apply` when the second door of a Room is unlocked** (709.5): *Restricted Office // Lecture Hall*, whose second half has a static ability. *Mirror Room // Fractured Realm* works.
- **Spells with a granted deathtouch do not kill** (702.2b): *Pestilent Spirit*.
- **A legendary sorcery can be cast without a legendary creature or planeswalker** (205.4e): *Urza's Ruinous Blast*. No verified card has this rule yet.
- *Wasp of the Bitter End* is no fault: no supported card is a Bolas planeswalker, so its trigger cannot be shown yet.

**For host A, no parked card**

- `$created_token_N` and `$created_ability_N` follow the slots of the object store (`crates/vizier-compliance/src/observe.rs`), and a new object takes a slot that has become free. So a token made first can be
  `$created_token_2`. Equal scripts give equal names, but a change of the store would rename the tokens in cases with two kinds of them. Names in the order of creation would be safer.
- *The Masters of Evil* finds no "Plan card" and *Phantom Carriage* no card with disturb, because none is supported. Both cards are accepted without the find.

**Extended after the first reading or by a scan.** About 50 cards had right facts, but a printed part without a proof. They got a further or a stricter case, and those that had been read were read again.
`scn check` of the next kit asks for most of these parts itself: the owner and the kind of object in a trigger, each half of a color pair or of two token keywords, a later sentence of an ability, "rest on the bottom",
"tapped and attacking", "attacks alone", "leaves the battlefield" and what a created token is.

**Checks of the whole wave.** All cases that can be reordered pass with their permanents in reverse order, except the parked ones. All cited rule numbers exist.

**Time and tokens.** 157 minutes from the first writer to the last verdict, with at most three writers and one reader. About 13.8 million tokens for the agents: 7.8 million for the first round of
writing, 1.6 million for the reworked cards and 4.4 million for the readers.
