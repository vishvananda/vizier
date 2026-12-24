# Twelfth wave of host A (W12)

24 December 2026. Base `9021ca1320`, kits `K12` (tasks `A551` to `A557`) and `K13` (tasks `A558` to `A563`), collected with `K13`.

| | |
|---|---|
| Cards | 136: 132 accepted, 4 parked (2 engine, 2 without a possible fact) |
| Of these | 73 new cards, the last ready ones of host A on this base (72 accepted), and 63 older cards whose old case proves too little (60 accepted) |
| Cases | 393, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 398 of 399 first answers agree. The other one took the two triggers of *Cactusfolk Sureshot* in the other order (603.3b), which the script does not name |
| Audit by the lead | 21 accepted cards, chosen at random, and 5 cards (15 cases) of `W12-more` of host B, its newest wave. The result was predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 15 cards, most of them because a fact was removed or changed after a run. Each one was derived again by hand |

**The older cards.** 32 of the 63 had one case that passes also when the card has no text, and 31 had only a refusal. The new cases have names of their own (`card-name-word`). The old files are not changed and stay in the tree;
`promote.txt` names only the new cases.

**Parked, confirmed by hand.** The scripts are in `scenario-waves/a/parked/`.

- *Oracle of Bones* (608.2g): the player view stops with `InconsistentFact("decision.object_choice.options")` at the free cast of an instant or sorcery when two cards are in the hand. The native engine passes.
- *Dance of the Dead* (601.2): after one copy has resolved, the player view refuses the cast of a second copy on another creature card in a graveyard (`PlayerView action binding: InvalidAction`). The native engine passes.
- *Goblin Spy* (401.5) and *Revelation* (400.2): the whole card only reveals cards, and a `.check` has no fact for a revealed card. No engine fault was seen.

**Extended after a reading.** These cards had right facts, but a printed part without a proof. They got a further or a stricter case, and a reader predicted it: Loot, the Key to Everything, Four Knocks, Terror Ballista, Cactusfolk
Sureshot, Leonin Lightbringer, Purple Worm, Tangletrove Kelp, Kithkeeper, Spider-Man, Brooklyn Visionary, Gavony Dawnguard, Shimmercreep, Starfield Shepherd, Heartfire Hero, Stone Calendar, The Wretched.

*Belligerent Sliver* was parked first, but the engine is right: two creatures could block the Sliver with menace and Lure together, so they had to (509.1c). The new script has only one possible blocker.

**Known gaps in accepted cards**

- *Obosh, the Preypiercer*: companion acts from outside the game, which a script cannot state (skipped).
- *Koma, World-Eater*: the removal controls give no answer, because the card does not compile without one of its parts.
- Not shown, named in the verdicts: Octomancer (a token that is no creature), Juggernaut (a turn in which it cannot attack), Trapped in the Tower (the creature gains flying later), Bloodpyre Elemental and the Equipment cards (the
  sorcery timing), Heartfire Hero and Fire-Belly Changeling (the limit starts again in a later turn).
- The end of many effects "until end of turn" and a declined choice are not shown for each card. The verdict of each card names them.

**Changes of the briefs**

- Vivid needs two permanents of one color and a colorless one. A gained shroud needs a legal case in response to a spell. Two blockers can meet Lure on a creature with menace.
- New script forms: web-slinging, venture and the rooms of a dungeon, waterbend, warp, a paid ward cost, the promise of a gift.

**Time and tokens.** 47 minutes from the first writer to the last verdict, with at most three agents. About 2.6 million tokens for the agents: 1.8 million for the writers, 0.8 million for the readers.
