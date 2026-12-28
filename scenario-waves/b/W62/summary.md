# Sixty-second wave of host B (W62)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

Every landed case passes alone. The question was what happens when three of them, with all their cards and answers, are played one after the other in one game. The finds were then made as small as possible, and each was followed through the packs.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A attacks, and B, who has Obosh, the Preypiercer, casts Fog | 615.1, 616.1, 510.2 | **the game stops** on both boundaries: `invalid_in_flight_cursor` | the same without Obosh |
| 02 | Hill Giant is blocked by Vedalken Outlander (protection from red) beside Obosh | 702.16e, 615.1, 616.1 | **the game stops** on both boundaries, the same message | the same without Obosh |
| 03 | A reveals Grizzly Bears as a cost of Charge of the Forever-Beast and then casts them | 601.2b, 701.20a, 608.2h, 400.7 | player view only, stops: `Graph(IncompleteKnowledge)` | A casts another Grizzly Bears |
| 04 | Chaos Charm deals 1 damage beside Dictate of the Twin Gods and Fiery Emancipation | 616.1, 700.2 | player view only, stops at the question of the order: `Graph(IncompleteKnowledge)` | only one of the two enchantments |
| 05 | A taps Sol Ring for mana and casts Flame Javelin with two Mountains | 107.4e, 601.2h, 106.4 | player view only, stops: `autotap has no payment` | Sol Ring is not tapped before |
| 06 | A casts Curse of the Werefox beside Tippy-Toe, Terrific Partner | 614.1a, 111.1, 303.7 | **the game stops** on both boundaries: `ability_definition` | the same without Tippy-Toe |
| 07 | A casts Intrepid Adversary with five mana in the pool and pays once more | 118.3, 106.4, 603.12 | player view only, stops: `cannot_pay` in the automatic payment | the same with four mana |

**Please take 1 and 2 first: they need only one card and a Fog or a protected blocker.** They were sent as a note on the same day.

## How wide each fault is

**1 and 2 are one fault.** It needs *Obosh* on the battlefield, on either side, and damage that is prevented **completely**. The effect of *Obosh* need not apply. Also: a red sweeper that hits a creature with protection from red, *Healing Salve*, *Samite Alchemist*, *Swift Maneuver*, *Energy Storm*, *Channel Harm*, *Angel of Suffering*, *Pearl Shard*. If a part of the damage is left, the game is right. All other cards that change damage are right in 820 combats with *Fog* and in 8,000 pairs of effects; *Obosh* is the only one.

**3.** Three cards do it, all with "reveal a creature card from your hand" as a cost and damage that depends on that card: also *Disaster Radius* and *Monstrous Emergence*. The view stops when the revealed card leaves the hand in the same turn, also by a discard (*Jace's Archivist*). 220 other cards that reveal something from a hand are right.

**4.** Any two effects that change the damage and must be put in an order. *Shock* is right, but the view stops when the damage is one part of a larger text: **all 44 cards with modes that were tried** (*Boros Charm*, *Slagstorm*, *Jund Charm*, *Izzet Charm*), and 43 cards that do something else as well (*Skullcrack*, *Wildfire*, *Hour of Devastation*, *Bonecrusher Giant*, *Turn // Burn* fused, *Tracker*).

**5.** The two colorless mana must already lie in the pool, and a land must pay another symbol of the cost. 14 cards: *Flame Javelin*, *Beseech the Queen*, *Advice from the Fae*, *Tower Above*, *Reaper King*, *Karn, Gilded Guardian*, *The Reaper, King No More*, *Monastery Messenger*, *Defibrillating Current*, *Reputable Merchant*, *Gurmag Nightwatch*, *Temur Tawnyback*, *Magmablood Archaic*, *Reigning Victor*. If the whole cost comes from the pool, or all of it from lands and *Sol Ring*, the view is right. About 1,200 other mana costs were paid partly from the pool: all right.

**6.** *Doubling Season*, *Mondrak*, *Divine Visitation*, *Jolene* and *Academy Manufactor* are right beside the same spell. *Peregrin Took* and *Chatterfang, Squirrel General* stop the engine like *Tippy-Toe*: all three add a token of another kind. No other card that attaches or copies a token stops beside an effect that changes tokens, in any of the five packs.

**7.** *Bloodthirsty*, *Intrepid*, *Primal*, *Spectral* and *Tainted Adversary* ("any number of times"). The view pays as often as it can, and stops if the pool holds more than a multiple of the cost. W17 had only noted that the view pays the maximum.

## What shows nothing new

- **Three landed cases in one game:** 25,000 games, 15,600 of them come to their end; besides the files above only *Fires of Mount Doom*, which is W56 07.
- **Both players pay in the middle of a landed case:** 3,500 moments, with *Shock* by each player.
- **Cards that hide or show something**, and then both players act: 3,200 games.
- **After 9,000 landed cases** the other player casts *Shock*: only the companion of W61.
- *Skymarcher Aspirant* and other cards with Ascend stop the engine at a loyalty ability, but only when the state itself starts with ten permanents and without the blessing. No game comes there, so there is no file.

The cards are in the corpus already, so nothing is promoted by this wave.
