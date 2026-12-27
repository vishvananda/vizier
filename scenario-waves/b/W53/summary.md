# Fifty-third wave of host B (W53)

27 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`, tasks `B1316` to `B1326`.

An attack on the 120 cards that the list of alpha for this preview marks with `worker`, and three surveys that began with a fault of the attack.

| | |
|---|---|
| Faults found | 12 files in `faults/`, each the smallest case |
| Cases that pass and show something new | 120, on 93 cards (`more-cases.txt`). 27 cards showed nothing new |
| Reader | 115 of 120 first answers agree. In four of the five others the reader was wrong; the fifth is settled by a ruling |
| Read by the orchestrator | every case. Seven were changed after the reading: a title or a rule number in five, a fact that depended on the order of two abilities or on the land that pays in two |
| Changed answers for older fault files | 7 in `forms/` |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A player leaves when asked which permanents or cards to choose (Reprocess), and a Shock of the other player resolves | 800.4a, 104.3a | wrong player: `no_priority`; later spells stop with `event_apply` | the same with Opt, where one card or a yes is asked |
| 02 | A Clone enters as Rescuer Sphinx, returns a permanent and has the counter | 707.5, 614.12a | stops: `event_apply` | the Sphinx itself; a Clone that declines |
| 03 | With Panharmonicon the second ability of job select attaches the Equipment to its own Hero | 702.182a, 701.3a | wrong result: the Equipment stays on the first token | one ability |
| 04 | Bre lets A cast an Adventure of mana value 3 from a card of mana value 4 after a gain of 3 life | 715.3a, 202.3 | the cast is not offered | 5 life gained |
| 05 | A Clone enters as Gorger Wurm and devours a creature | 707.5, 702.82a | player view only, stops: `InconsistentFact("decision.devour.program")` | the Wurm itself; the native boundary |
| 06 | Players cannot draw cards (Maralen), so a draw is no way to pay the cumulative upkeep of Psychic Vortex | 614.17b, 702.24a | the payment is accepted, and the Vortex stays without a draw | the same without Maralen |
| 07 | Two instances of casualty 1 are paid (Silverquill and a Spark Double of it), and Stifle stops one of the two copies | 702.153b | wrong result: one ability makes both copies | instances of two different cards (Silverquill and Anhelo) |
| 08 | A spell is cast for eight energy (Nissa), so X can only be 0 | 107.3b | X = 3 is accepted and then ignored | X = 0 |
| 09 | Stomp is cast with Access Maze for 2 life and not for the 3 of the Giant | 715.3a, 715.3b, 202.3 | wrong result: 3 life | the same with Bolas's Citadel |
| 10 | A Clone enters as Pharagax Giant and the opponent pays tribute | 702.104a, 707.5 | stops: `invalid_in_flight_choices` | the Giant itself |
| 11 | A token copy of Patched Plaything was not cast from the hand, so it has no -1/-1 counters | 707.2, 614.12 | stops: `program_evaluation` | the Plaything cast from the hand |
| 12 | Divide by Zero returns a copy of a spell, and A is asked to learn | 707.10a, 701.48a | player view only, stops: `IncompleteKnowledge` | the original spell; a token |

## How wide each fault is

**1. A player who leaves at a question for a group of objects.** The repair of W51 1 to 3 covers the questions for one card and for a yes. The survey with a *Shock* after each concession (one case for each card with a question) fails in this way for 77 of the 4,290 cards of the first two packs: a sacrifice (*Wildfire*, *Plaguecrafter*, *Tainted Aether*, *Liliana, Dreadhorde General*), the cards to keep (*Breakthrough*), cards of a graveyard (*Gravepurge*, *Forever Young*), targets with a number (*Blessings of Nature*). A concession a moment earlier or later is right. All other differences of the survey belong to W51 9, 10, 11 and 15.

**2, 5, 10 and 11. A copy of a creature that does something as it enters.** Each creature of the five packs with such a text (about 850) was copied by *Clone* and by *Cackling Counterpart*, and each answer of its landed cases was tried. Creatures with 0/0 were copied beside *Glorious Anthem*.

| Creature | *Clone* | Token copy |
|---|---|---|
| devour, amplify and the same in words (*Wood Elemental*, *Dracoplasm*), 33 cards | the view of a player stops (5) | right |
| tribute, 11 cards, and four that enter as a copy with one more change (*Spark Double*, *Altered Ego*, *Undercover Operative*, *Dominion Saboteur*) | stops on both boundaries (10) | right |
| "enters with ... if you cast it from your hand": ten *Myojin*, *Patched Plaything*, *Freestrider Commando*, *Slumbering Trudge*, *Apocalypse Hydra*, and *Scaleguard Sentinels*; 15 cards | right | stops (11) |
| *Rescuer Sphinx* | stops (2) | stops (2) |

11 has the same diagnosis as W38 6 (a token copy of a creature that escapes with a counter), which is repaired. In this survey no other creature stops the engine or the view of a player. The same creatures put onto the battlefield without a cast, or exiled and returned, show nothing new.

**3. Equipment that makes its own bearer.** It is not only job select. *Living weapon* and *For Mirrodin!* do the same: 22 Equipment cards were tried. In 15 of the games the bonus stays on the first token; with living weapon the second Germ then dies as a 0/0. The other seven give no power there (*Glimmer Lens*, *Bonehoard* with empty graveyards), so the game does not show it.

**4 and 9. The mana value of a card and of the half that is cast.** They belong to W49 1, 2 and 15 (*Fires of Invention*, *Gaddock Teeg*). 541 landed cases of 82 cards that look at the mana value of something that is cast ran again with an adventurer card in the place of the cast card. Only *Bre* refuses an Adventure that fits. For the life payment the engine is wrong if the cost is one of several offers (*Demon of Fate's Design*, *Access Maze*; with the door of a Room 11 life in place of 4), and right with *Bolas's Citadel*, *Xander's Pact*, *Inside Information*, *Nashi*, *Gwenom* and *Bismuth Mindrender*.

**7. Casualty.** *Anhelo* with a copy of itself fails in the same way as *Silverquill*. *Ashad* with a copy of itself refuses the second payment (`cannot_pay`). It looks as if equal instances are merged into one, because two instances of different cards are right.

Casualty is also not offered for a spell that cascade casts. That is the known fault of the kicker of a free cast, so it has no file here.

## The 75 parked cards of the list

All their parked scripts ran again on this preview. *Lord of the Forsaken* (host A) passes now. Six more pass, but they were parked because no fact can show their text: *Field of Dreams*, *Telepathy*, *Lens of Clarity*, *Keeper of the Lens*, *Imperial Mask*, *Pious Kitsune*. The other 68 fail as before.

## Older fault files

Seven older files pass only with a changed answer, because the engine asks in another way now: W40 4 and 5, W44 1 and 4, W46 1 and 2, W50 7. The new scripts are in `forms/`; the facts are the same.

## What still runs

The concessions on the packs 3 to 5, the unused *Words of Worship*, *Overwhelming Splendor*, *Dress Down*, and the checks of W52 that the old packs did not finish. In the first pack the differences are all explained by the added spell or by the text of the card.

The cards are in the corpus already, so nothing is promoted by this wave.
