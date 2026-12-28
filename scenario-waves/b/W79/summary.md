# Seventy-ninth wave of host B (W79)

28 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Five surveys without new cases.

This wave did not go through cards. Five questions were played as tables, each with many cards: one event by every way it can happen; "may" and "if you do" beside effects that forbid the action; objects that have left; two objects where the text speaks of one; durations and added turns. Each reported fault was checked again with other scripts and other cards. Then the landed cases ran in packs with 6,800 cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Cruel Grimnarch cannot make B discard a card beside Tamiyo, so A gains 4 life | 101.2, 608.2d | B is asked for a card, and with the answer **the game stops**: `empty_event_transaction` | Mind Rot |
| 02 | Ashnod attacks with Alexios, which cannot be sacrificed, so A creates no Powerstone | 101.2, 608.2d | A must name Alexios, and **the game stops**: `empty_event_transaction` | Grizzly Bears |
| 03 | Parallel Lives doubles the copies that Mirage Phalanx and Craw Wurm create, so A creates four | 614.1, 702.95a | **the game stops**: `effect_identity` | without Parallel Lives |
| 04 | Panharmonicon lets Idris exile Sol Ring and Mind Stone, and X is the sum of both mana values | 607.3, 603.2d | **the game stops**: `zone_change` | one trigger |
| 05 | Panharmonicon lets Summoner's Egg exile two creature cards, and both enter when the Egg dies | 607.3 | **the game stops**: `program_evaluation` | one card |
| 06 | Emberhorn Minotaur is exerted before an extra turn of A and does not untap in it | 701.43a, 502.3 | **the game stops** in the untap step: `event_apply` | not exerted |
| 07 | A controls only Alexios, which cannot be sacrificed, so Victimize returns nothing | 101.3, 608.2c | A names Alexios, it stays, and both cards return | Craw Wurm |
| 08 | Alexios is the only other creature and cannot be sacrificed, so Xathrid Demon is tapped and A loses 7 life | 101.2, 608.2c | A names Alexios, and nothing happens | without Alexios |
| 09 | A searches the library with Sylvan Scrying, and Archivist of Oghma gives B a life and a card | 701.23a, 603.2 | nothing triggers | Lay of the Land |
| 10 | A discards the hand with Dangerous Wager, puts Shock on top of the library with Library of Leng and draws it again | 614.1, 614.6 | A is not asked | Tolarian Winds |
| 11 | Beside Solemnity B cannot pay the tribute of Pharagax Giant and is dealt 5 damage | 702.104a, 608.2d | B may pay, and nobody is dealt damage | without Solemnity |
| 12 | Zhur-Taa Goblin can get no counter beside Solemnity, so it gains haste and attacks | 702.136a, 614.12 | A may choose the counter and gets nothing | without Solemnity |
| 13 | Beside Worms of the Earth the land that Risen Reef finds cannot enter, so A puts it into the hand | 608.2d, 101.3 | A may choose the battlefield, and the card stays on the library | without the Worms |
| 14 | Grizzly Bears cannot become untapped under Blossombind, so Soldevi Golem stays tapped as well | 608.2d, 101.2 | A may choose it, and the Golem untaps | Pacifism |
| 15 | Ixidron turns Prodigal Sorcerer face down while its ability is on the stack, and B is still dealt 1 damage | 113.7a, 708.2 | player view only, stops: `IncompleteKnowledge` | only a Shock on the stack |

**Please take 09 first:** it needs no unusual card. *Evolving Wilds* or *Sylvan Scrying* and one card that watches searches are enough. After it 06 and 01, because the game cannot go on.

## 06 and 10 depend on the other cards in the pack

Both pass in a pack that holds only the cards of the game, and both fail in a pack with 6,800 cards. One more card in the pack is enough, and it can be in a graveyard. For 06 it is a card that speaks of the attacked or defending player: *Hellrider, Nefarox, Overlord of Grixis, Hooded Horror* and *Raid Bombardment* do it, *Goblin Guide, Rafiq of the Many* and *Aurelia, the Warleader* do not. For 10 it is a card that changes draws: *Alhammarret's Archive, Notion Thief, Stinkweed Imp, Abundance, Laboratory Maniac* and seven others do it, *Necropotence* and *Words of War* do not. So each file has such a card in the graveyard of B, and in a published pack the fault is always there. W45 and W75 name two other faults of this kind.

**The landed cases in large packs.** All cards of 100,032 of the 102,700 cases are together in one of five packs with 6,800 cards. These cases ran there on the native boundary, and apart from 128 templates that need values first, only seven gave another result. None of the seven shows a fault of the game: `BRC/machine-god-s-effigy`, `BRC/machine-god-s-effigy-copy-of-copy` and `SNC/spara-s-adjudicators-blood-moon` name an ability by its number, and in the large pack a copied or granted ability has another number; `SHM/helm-of-the-ghastlord-two-colors` gives an order of three triggers, and their numbers move in the same way; `foundation/sets62/a-card-in-hand-with-another-name-is-cycled` names a card that is not in that pack; `MKC/inspiring-statuary` and `foundation/keywords4/improvise-grant` need a card with improvise (W75). So the suite holds for the published pack, but it has no game like 06 and 10.

## How wide each fault is

**01: a choice for a player who cannot discard.** Cards that go on after the discard do it: also *Skullslither Worm, Plaguecrafter, Momentum Breaker, Aclazotz, Deepest Betrayal, Pox, Syphon Mind, Refurbished Familiar* and *Liliana, Waker of the Dead*. *Mind Rot, Hymn to Tourach, Burglar Rat, Delirium Skeins* and *Wheel of Fortune* ask nobody and are right, and so are *Cruel Edict* and *Fleshbag Marauder* for the sacrifice. W76 09 is *Sigarda* beside *Pox*. A ruling of *Tamiyo* names it. The file has no line for an answer, because there is none.

**02, 07 and 08: a sacrifice that is impossible.** When only *Alexios, Deimos of Kosmos* or the creature with *Assault Suit* is there, the engine asks for it. With *Ashnod, Flesh Mechanist* and *Gut, True Soul Zealot* the game then stops. *Victimize* and *Dreadfeast Demon* go on as if it was sacrificed, and *Xathrid Demon* as if it was satisfied. *Lord of the Pit* is right. When another creature is there, *Victimize* takes Alexios too, and the other creature stays; W41 16 is the same for *Keldon Twilight*. Rulings of all three cards name it.

**03:** also with *Doubling Season, Anointed Procession, Mondrak, Glory Dominus* and *Primal Vigor*, and also when the paired creature enters later. *Chatterfang, Squirrel General* is right.

**04:** also with a copy by *Strionic Resonator*. *Banisher Priest* and other cards that take a target are right with two.

**05:** also with *Clone Shell*, and also when the second card is no creature. W46 09 and W66 05 stop in the same way.

**06:** also *Glory-Bound Initiate*. With a turn of the opponent between, all is right. The summary of W24 names it, but without a file. W74 03 (an exerted creature that phases out) stops with the same message.

**09:** no trigger for *Sylvan Scrying, Farseek, Skyshroud Claim, Worldly Tutor, Enlightened Tutor, Evolving Wilds, Terramorphic Expanse, Expedition Map, Sakura-Tribe Elder* and *Wood Elves*, and none when nothing is found. *Lay of the Land, Rampant Growth, Demonic Tutor, Diabolic Tutor, Eladamri's Call, Fabled Passage* and *Polluted Delta* are right. *Ob Nixilis, Unshackled* and *Wan Shi Tong, Librarian* see it in the same way. *Psychogenic Probe* sees each shuffle.

**10:** also *Wheel of Fortune, Windfall, Reforge the Soul* and *Whispering Madness*: spells that discard the hand and then draw. *One with Nothing, Magus of the Wheel* and *Mind Rot* ask. A ruling of *Library of Leng* names it.

**11 to 14: "may" offers something impossible.** 11 also *Ornitharch*, 12 also a creature beside *Rhythm of the Wild*, and *Melira's Keepers* beside it without *Solemnity*. 13 also *Parcelbeast*; the answer "no" is right. 14 also with *Frozen in Ice*. Rulings of *Solemnity, Zhur-Taa Goblin* and *Blossombind* name three of the four. The files have no line for the answer: with only one possible answer nobody needs to be asked. W78 03 and 04 and W74 14 and 15 are of the same kind.

**15:** also *Spikeshot Goblin*. The native boundary is right. W43 14 and W73 12 stop with the same message.

## Known faults that were met again

- **W69 07 is much wider.** "For as long as" does not end when the source phases out: *Sower of Temptation, Dragonlord Silumgar, Mind Flayer, Old Man of the Sea, Vedalken Shackles* and *Rubinia Soulsinger* keep the creature, *Aegis Angel* keeps it indestructible, *Tawnos's Weaponry* keeps it larger, and *Dungeon Geists* keeps it tapped (702.26f).
- W69 13 also for *Burning Inquiry* beside *Library of Leng*.
- W74 15 with *Kin-Tree Nurturer*. W75 05 and W43 10 with *Truce, Temporary Truce* and *Trade Secrets*.
- W41 12 with *Determined Iteration* and a token doubler. W53 03 also with "For Mirrodin!".

## Checked and right

- Durations and turns: "until end of turn", "until your next turn", "until the end of your next turn", "at the beginning of the next end step", goad, stun counters, raid, morbid and revolt with extra turns, skipped turns, *Time Stop, Sundial of the Infinite* and an additional cleanup step.
- Objects that have left: power, counters, controller and mana value of sources, targets and sacrificed creatures, delayed triggers, kicked creatures and linked exile.
- Two tokens for "that token" with *Twinflame, Kiki-Jiki, Mirror Breaker, Saheeli Rai, Feldon of the Third Path* and others; two exiled cards for *Soul Foundry, Duplicant, Chrome Mox* and *Prototype Portal*; squad, offspring, embalm and encore with a doubler.
- Paid and lost life, mill, tapped permanents, returned cards, scry and surveil, by each way that was played.

## Doubtful

- A source phases out while its trigger with "if" is on the stack: *Nim Abomination* does not take the 3 life, *Howling Mine* gives no card, *Mana Vault* deals no damage. When the source has returned to the hand, the engine uses what was last known, and it does the same for the power of a phased-out source. No ruling names it (603.4, 608.2h, 702.26b).
- *Kenessos, Priest of Thassa* beside *Grafdigger's Cage*: after a "yes" the card stays on top, and nobody is asked to put it on the bottom.
