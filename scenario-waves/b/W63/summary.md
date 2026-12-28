# Sixty-third wave of host B (W63)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

W62 played landed cases one after the other in the main phase. This wave let such games go on into combat and into the next turn, and then asked what happens when a card finds nothing: an empty graveyard, no target, X = 0. The finds were made as small as possible, and each was followed through the packs.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Paradox Kraken dies and conjures a card into the hand of A; B casts Shock with a Mountain | 601.2h, 400.2 | player view only, stops: `PlayerView autotap`, `InvalidObservation` | Grizzly Bears die |
| 02 | Keranos reveals Shock, and A casts this Shock before the ability of Keranos resolves | 603.3, 400.7, 117.1a | player view only, stops: `Graph(IncompleteKnowledge)` | the same without Keranos |
| 03 | Ancestral Vision has no mana cost and cannot be cast from the hand | 118.6, 202.1b, 601.2h | an engine fault in place of a refusal: `ability_definition` | cast for nothing with Omniscience |
| 04 | Ghastly Conscription targets a player whose graveyard holds no creature card | 101.3, 608.2c, 701.40a | **the game stops** on both boundaries: `empty_event_transaction` | one creature card in that graveyard |
| 05 | Meteor Swarm is cast with X = 0 and has no target | 107.3a, 601.2c, 601.2d | **the game stops** on both boundaries: `program_evaluation` | X = 1 with one target |

**Please take 4 and 5 first:** the engine itself ends the game.

## How wide each fault is

**1.** The automatic payment of the player who cannot see the conjured card. It is still so in the next turn. Payment by hand is right, and so is the automatic payment of the player who holds the card. Seen with *Paradox Kraken*, *Emerald Collector* and *Jet Collector* (hand), and with *Toralf's Disciple*, which conjures into the library: there neither player can pay automatically. W21 had noted this in one sentence, without a file.

**2.** The card that was revealed as it was drawn leaves the hand while the ability that saw it waits on the stack. A cast (*Shock*, *Murder*) and a discard (*Faithless Salvaging*, *Rain of Revelation*, *Fateful Showdown*) both do it. *Primitive Etchings* with a creature that has flash is the same. After the ability has resolved, all is right. 365 other permanents that speak of a drawn, discarded or revealed card are right in 2,000 games.

**3.** *Ancestral Vision* and *Inevitable Betrayal*, the two cards of the packs that have a target and no mana cost. The view never offers the cast, so only a request to the engine itself gets the fault. *Living End*, *Restore Balance*, *Wheel of Fate*, *Crashing Footfalls* and the other cards without a target are refused with `cannot_pay`, which is right.

**4.** Lands and sorceries in that graveyard do not help, and it is the same for the own graveyard. About 100 other spells that exile from a graveyard, manifest or put cards onto the battlefield are right when they find nothing.

**5.** Also with no creature on the battlefield, and also when the empty target group is written out. About 190 other spells that divide something or take "any number of" or X targets were tried without a target: they are right, or they refuse because they need one.

## Seen again, no new files

- **The Role fault of W55 01:** *Witch's Mark*, *Conceited Witch // Price of Beauty* and *Eriette's Whisper* do it too. A Role that leaves because a second one takes its place, or because the creature returns to the hand, is right. All other tokens that die are right (three packs, 685 cards that make a token).
- *Chance for Glory* is W54 01 (an ability that waits for the extra turn). *Fires of Mount Doom* is W56 07.
- *Collective Voyage* and *Spectral Adversary*: the view pays an optional cost as often as it can (W17).

## What shows nothing new

- **Landed cases with combat and the next turn:** 8,300 games, 6,200 of them come to their end, and 2,650 go on into the main phase of the other player.
- **Two effects that replace the same kind of event** (draw, life, counters, tokens, death, mill, discard): about 3,250 pairs in three packs.
- **A commander and all spells that move a creature** (3,384 spells, 15,200 games): it went to the command zone 615 times, and in 217 of these games it was cast again.

Three surveys were still running when this wave was closed: spells and abilities that find nothing, a commander beside permanents that move it, and a payment by both players after each landed case. They belong to W64.

The cards are in the corpus already, so nothing is promoted by this wave.
