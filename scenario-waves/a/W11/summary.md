# Eleventh wave of host A (W11)

24 December 2026. Base `9021ca1320`, kit `K11`, tasks `A491` to `A550`.

| | |
|---|---|
| Cards | 720: 700 accepted, 20 parked (16 engine, 2 lost questions and 1 extra question of the runner, 1 grammar) |
| Cases | 1,825, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 1,847 of 1,854 first answers agree. In two cases the reader was right and the case was repaired (*Unliving Legionnaire*, *Jack of Hearts*: a permanent of the state block must not count as entered this turn). Two are errors of the reader (*Lorehold Apprentice*, *Keepsake Gorgon*), one script changed while the reader answered (*Tandem Lookout*, read again blind), and two are the rolls of *Herald of Hadar*, which no rule derives from a seed |
| Audit by the lead | 21 accepted cards, chosen at random and new to the lead, and 5 cards of W12 of host B, its newest wave. The result was predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 33 cards, most of them because a fact was removed or changed after a run. Each one was derived again by hand |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/a/parked/`.

- **The player view stops with `IncompleteKnowledge`** at an optional choice, seven cards: *Ravenous Gigamole* (608.2d, a card among the milled cards), *Contagious Vorrac* (701.34a, proliferate after a look at four
  cards), *Eyes of the Watcher* (an optional {1} before a scry), *Undercity Scavenger* and *Namazu Trader* (608.2c, 608.2d, an optional sacrifice before a scry or a surveil; the native run finds no form for the
  answer after the sacrifice), *Joo Dee, One of Many* (701.25a, the surveil of an activated ability). *Fated Return* (701.22a) stops with `Checkpoint(RevealedDraw)` at the scry 2 after a card came back from a graveyard.
- *Lord of the Forsaken* (601.2g, 605.3a): "Pay 1 life: Add {C}" is counted only once by the check before the cast, so a spell that needs it twice is refused.
- *Infirmary Healer // Stream of Life* (601.2c, 107.3a): a prepared copy with X and a player as its target is refused (`illegal_target_decision`).
- *Skyclave Aerialist // Skyclave Invader* (608.2c): an extra question "you may put it onto the battlefield" for a card that is no land. The cause of *Risen Reef* from W08.
- *Twist Reality* (701.62a): manifest dread as a mode of an instant, `invalid_resolution_effect`.
- *Yathan Roadwatcher* and *Wick's Patrol* (701.17b, ruling of 26 July 2024): "mill N cards. When you do" must not trigger if the library has fewer than N cards.
- *Brawn, Amadeus Cho* (118.7e, 702.193b): the power-up {4}{G/U} less {1}{G/U} can cost {3}; the engine always asks for one green or blue mana.
- *Nether Traitor* (603.6c): the ability of the card in the graveyard does not trigger when another creature of the same player dies.
- *Heliophial* (608.2h, 113.7a): the damage counts the charge counters of the sacrificed source: `ENGINE FAULT: event_apply`, also with counters from the state block.
- *Gallifrey Council Chamber* (106.6): its restricted mana does not pay for a Time Lord spell; an Alien spell works.
- **The runner loses a question** (608.2c): *Deeproot Wayfinder* (the land after the surveil), *Cacophony Scamp* (the proliferate after "you may sacrifice it").
- *Titans' Nest* (grammar, 106.6): "a spell that's one or more colors" is read as more than one color, so the mana pays only for multicolored spells.

**Extended after a reading.** These cards had right facts, but a printed part without a proof. They got a further or a stricter case, and a reader predicted it: Ultron Drone, Bold Biochemist, Unliving Legionnaire, Urza's
Workshop, Trenchpost, Lich Lord of Unx, Grave Researcher, Archangel Avacyn, Lord Skitter's Butcher, Deliberate, Stand United, Fill with Fright, Wild Hypothesis, Charnel Serenade, Psychic Whorl, Treacherous Werewolf, Tandem
Lookout, Wingcrafter, Leonin Lightscribe, Witherbloom Apprentice, Karok Wrangler, Silverquill Apprentice, Lorehold Apprentice, Cloudspire Coordinator, Jack of Hearts, Pygmy Troll, Gisa and Geralf, Auriok Champion, Acolyte of
the Inferno, Bloodcurdler, Tenured Oilcaster, Sidisi, Lifecrafter's Bestiary, Threats Around Every Corner, Kilo, Gatherer of Graces, Lilypad Village, Lion Sash, Liliana, the Last Hope, Awaken the Honored Dead, Forging the
Tyrite Sword, Ecstatic Awakener, Together Forever, Grim Bauble, Magda, Higure, Reaper of the Wilds, Ancient Copper Dragon.

*Reborn Hero*, *Emberheart Challenger* and *Umbral Collar Zealot* were parked first, but the engine is right: the caster's own Shock is in the graveyard before the state-based actions and counts for threshold (608.2n, 704.3),
*Nighthaze* draws a card, and the answer that keeps a surveiled card can be the number 2.

**Known gaps in accepted cards**

- A limit that no case can show with this base: *Forging the Tyrite Sword* (no card named Halvar, God of Battle in the pack), *Thorin, Company's Leader* (no battle card compiles), *Point the Way* (one card too many in a library
  search is a setup error of the runner and no refusal).
- Not shown, named in the verdicts: Bone-Cairn Butcher (only attacking tokens), Harbinger of Spring (only a Spirit card), Harmonic Prodigy ("you control"), Chameleon, Master of Disguise (the declined copy), Krydle (the scry).
- The end of many effects "until end of turn", a declined choice and the kind of a target are not shown for each card. The verdict of each card names them.

**Changes of the briefs**

- The number of a scry or surveil needs a script that moves the deepest card. Both halves of an "or", each type of a list, and a thing of another kind in each count need a case.
- "Once each turn" must not hide another limit; if the first use transforms or sacrifices the card, the second activation comes in response.
- New script forms: suspend, mayhem, ninjutsu, tribute, reconfigure, a prototype cast, maximum speed and crew, energy and counters as payments, the number 2 as the answer that keeps a surveiled card.

**Time and tokens.** 222 minutes from the first writer to the last verdict, with at most three agents. About 11.9 million tokens for the agents: 8.9 million for the writers, 3.0 million for the readers.
