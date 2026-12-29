# Ninety-seventh wave of host B (W97)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Sixteen surveys without new cases.

Some surveys followed an earlier find: types and colors that a card has only by an effect, each way to enter beside each entry effect, answers that the game must refuse, what a spell will be before it is cast, abilities and land plays read from the print, what happened this turn, counters that do something by themselves, costs and offers beside a prohibition, shields and redirected damage, an event that is changed twice, battles, and permanents whose owner is not their controller. The others went through the rules text sentence by sentence: what the rules forbid, order and time, values and identity, and the keywords. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Biotransference makes Grizzly Bears an artifact, and with Shimmer Myr A casts them in the turn of B | 601.3b, 613.1d | refused (`sorcery_timing`) | Ornithopter |
| 02 | Wear // Tear, cast fused, is red and white, and Pillar of the Paruns can pay for it | 702.102b, 709.4d, 106.6 | refused (`cannot_pay`) | City of Brass |
| 03 | Biotransference makes Hook-Haunt Drifter an artifact, and Foundry Inspector reduces its disturb cost to {U} | 601.2f, 702.146a, 613.1d | refused (`cannot_pay`) | Grizzly Bears |
| 04 | A plays Dryad Arbor beside Tayam, and it enters with a vigilance counter | 614.1c, 614.12, 305.1, 122.1b | the engine stops (`event_apply`) | Renata, with a +1/+1 counter |
| 05 | C lost 3 life and the game, and Cryptborn Horror enters with three counters | 614.12, 800.4a | no counters, and the Horror dies | C at 20 life |
| 06 | B controls Fear of Sleep Paralysis, and A cannot untap the stunned Grizzly Bears as a cost of Halo Fountain | 118.3, 122.1d | accepted, and the Bears stay tapped with the counter | A controls the Fear |
| 07 | B controls Narset and cannot have A draw three cards for Combustible Gearhulk, so B takes 12 damage | 121.2b, 121.3a | B may choose the draw and takes no damage | without Narset |
| 08 | A cannot choose the name of the Goblin tokens of Dragon Fodder for Conjurer's Ban | 201.4, 111.4 | accepted | Grizzly Bears |
| 09 | Two creatures attack, and B chooses that the shield of Healing Salve prevents the damage of Vampire Nighthawk first | 615.7 | nobody is asked, the order of the attack decides | Candles' Glow |
| 10 | A controls Platinum Emperion and cannot pay life for Cleansing, B pays nothing, and the Forest is destroyed | 119.8, 608.2d | A is asked and may "pay", and the Forest stays | without the Emperion |
| 11 | Beside Solemnity A cannot choose to put counters on the Forest for Wall of Resurgence, and it stays a land | 608.2d | A is asked, and "yes" makes it a 0/0 creature that dies | "no" without Solemnity |
| 12 | Beside Spirit of the Labyrinth A cannot pay the two draws for Psychic Vortex | 702.24a, 121.2b | one draw is enough | without the Spirit |
| 13 | Pariah moves the damage of Lightning Bolt to Silver Knight, whose protection from red prevents it | 702.16e, 614.9, 616.1f | the Knight dies | Craw Wurm |
| 14 | Harm's Way moves 2 damage of Lightning Bolt to Invasion of Dominaria, which loses two defense counters | 614.9, 120.3h | A is dealt all 3 damage | Craw Wurm |
| 15 | Raise the Alarm makes two Soldiers, Peregrin Took adds a Food, and Academy Manufactor makes a Clue, a Food and a Treasure of it | 616.1f, 616.2 | two Soldiers and a Food | Trail of Crumbs, without Took |
| 16 | Each player controls a Notion Thief, A activates Jayemdae Tome, and A draws the card in the end | 616.1f, 616.2, 614.5 | B draws it | Divination |
| 17 | A chooses Thought Reflection before Words of Worship for one draw, gains 5 life and draws a card | 616.1, 616.1f | nobody is asked, no card | without Thought Reflection |
| 18 | Enchanted Evening and Opalescence make Invasion of Dominaria a creature, and it cannot attack | 508.1a | it attacks and deals 3 damage | Glorious Anthem, made a creature in the same way |
| 19 | Blind Hunter haunts Craw Wurm, Song of the Dryads makes the Wurm a land, and the Hunter still triggers when it dies | 702.55b, 700.4, 603.2 | no trigger | without the Song |
| 20 | A reveals Thunderous Wrath for miracle, puts it back with Brainstorm, and the game goes on | 702.94b, 701.20a | the player view stops (`IncompleteKnowledge`), the native boundary is right | the card is not revealed |

**Order.** **13 first:** *Pariah* with a creature that has protection is an old and well-known pair, and the result is a dead creature. Then 16 and 15 (*Notion Thief*, *Academy Manufactor* and *Peregrin Took* are played together often), 09, 20 (*Brainstorm* and miracle), 17, 07, 11, 04 (it stops the engine), 01, 02, 03, then 10, 12, 06, 14, 18, 19, 05 and 08. 08 to 10 of W91, the umbra armor files of W93 (04, 05, 07), and the files of W95 and W96 that stop the game still come before all of these.

## The width of the faults

- **09: a shield with an amount never asks which damage it prevents.** Also *Swift Maneuver* on a player, and on *Craw Wurm* blocked by *Vampire Nighthawk* and *Hill Giant*: the order of the block decides whether the Wurm lives (own). In a survey also *Bandage, Samite Healer, Loxodon Anchorite, Split-Tail Miko, Conservator* and *Shield of the Ages*. *Candles' Glow*, the same shield with "you gain life equal to the damage prevented this way", asks, and all three answers are right (own). So the question exists already.
- **01, 02 and 03: before the cast the engine reads the printed card.** This is one family with 01, 02, 03 and 20 of W96, W58 08 and W75 12. 01: also *Raff Capashen, Ship's Mage* (own); in a survey also *Liberator, Gandalf the White, Quick Sliver, Yeva, Nature's Herald* and *Skittering Cicada*, with *Encroaching Mycosynth, Maskwood Nexus, Painter's Servant* and *Mycosynth Lattice*. Right with the same effects: *Foundry Inspector* (own), and in the survey *Mystic Forge, Chief Engineer, Inspiring Statuary* and *Ethersworn Canonist*. 02: in a survey also *Turn // Burn* and *Far // Away*, and *Obsidian Obelisk*; *Pillar of the Paruns* pays for *Terminate* (own). 03: in a survey also prototypes and modal back faces, with *Herald of Kozilek* and *Goblin Warchief*. **The matrix that the survey played has 37 forms of a cast and 55 readers**; without an effect that changes the spell, all of it is right apart from 02 and the known faults of bestow.
- **04:** also a *Forest* under *Living Plane* (own); in a survey also from the graveyard and the library, under *Nature's Revolt*, and with a keyword counter on *Blue, Loyal Raptor* beside *Maskwood Nexus*. A land that a spell or ability puts onto the battlefield is right (own: *Elvish Piper, Zombify*).
- **05:** the wide form of W69 09. In a survey also *Tainted Sigil, Chandra's Incinerator, Bloodsoaked Insight, Rakdos, Lord of Riots* and *Florian, Voldaren Scion*. The rulings of *Cryptborn Horror* (2012-10-01), *Rakdos* (2020-11-10) and *Chandra's Incinerator* (2020-06-23) say that the lost player counts. Cards that ask only whether an opponent lost life, or how many opponents did, are right.
- **06:** also *Gilder Bairn* with its own {Q} (own); in a survey also *Order of Whiteclay, Patrol Signaler, Safehold Sentry, Merrow Wavebreakers* and *Umbral Mantle*. Nothing is used up, so the cost can be paid again and again. Ruling of 2024-09-20.
- **07:** the wide form of W75 05 and W78 04: here another player makes the choice. Also with *Omen Machine*, and *Shakedown Heavy* (own); in a survey also *Tell Me What You See* and *Bane, Lord of Darkness*, and beside *Spirit of the Labyrinth*. The file has no line for B, like W78 04. If the repaired engine still asks B and refuses the draw, add the answer `false`.
- **08:** also *Predict*, and "Fire // Ice", both halves in one name (201.4b), for both cards (own); in a survey also *Unmoored Ego, Demonic Consultation* and *Spoils of the Vault*. *Meddling Mage* refuses these names (own). It changes hardly any game.

- **13: redirected damage ignores the protection of the new recipient.** Also *Nomads en-Kor* and *Harm's Way* with *Silver Knight* (own); in a survey also *Carom, Zealous Inquisitor, General's Regalia, Gideon's Sacrifice, Palisade Giant* and *Kjeldoran Royal Guard*, and a player with *Runed Halo* beside *Treacherous Link*. Damage that goes to the same creature directly is prevented (own: *Pyroclasm*). In the survey shield counters, *Phantom Wurm, Daunting Defender* and *Vigor* work on the new recipient, so only protection is missing there.
- **14:** in a survey also *Shining Shoal, Glarecaster* and *Mirrorwood Treefolk*. A planeswalker as the new recipient is right.
- **15:** in a survey also *Tippy-Toe, Terrific Partner*, and *Bilbo, Fellow Conspirator* in the place of the *Manufactor*. Right: *Peregrin Took* with *Draconic Visitor*, which makes a Dragon of the added Food (own), and in the survey *Academy Manufactor* with *Xorn*.
- **16: the draw of an ability is replaced only once, the draw of a spell as often as it must be.** Also the trigger of *Elvish Visionary* (own); in a survey also cycling, a Clue, *Archivist* and *Howling Mine*, and three players. The ruling of *Notion Thief* (2018-03-16) says who draws.
- **17:** in a survey also *Words of War, Words of Waste* and *Words of Wilding*, and beside *Notion Thief, Hullbreacher, Enduring Renewal, Asmodeus, Abundance* and dredge. It is the same family as 17, 18, 19 and 11 of W96 (616.1, nobody is asked).
- **18:** the battle blocks too (509.1a), and with *Liquimetal Coating* and *Ensoul Artifact* it attacks as well (own). It is worse beside a requirement: with *Thantis, the Warweaver* A may not leave the battle out of the attack (own), and in a survey *Lure* forces it to block. In the survey also with *March of the Machines, Karn's Touch* and *Mycosynth Lattice*.
- **20:** in a survey also *Terminus, Devastation Tide, Vanishment, Reforge the Soul, Temporal Mastery* and *Entreat the Angels*, with *Jace, the Mind Sculptor* too, and a card revealed for ninjutsu (*Ninja of the Deep Hours, Ingenious Infiltrator, Fallen Shinobi*). A card revealed for forecast is right. *Brainstorm* beside miracle cards is an ordinary game.
- **19:** in a survey also *Belfry Spirit, Cry of Contrition, Orzhov Pontiff* and *Absolver Thrull*, with *Imprisoned in the Moon*, and an animated *Mutavault* that dies as a land.
- **10:** the same when the *Emperion* belongs to B and A pays: right, A loses 1 life (own). In a survey also beside *Everybody Lives!*. *Killing Wave* does not ask a player who cannot pay (own). It is a sibling of W73 09.
- **11:** in a survey also *Noyan Dar, Roil Shaper* and *Cyclone Sire*. The ruling of *Solemnity* (2017-07-14) says "that player can't choose to do so". It is the wide form of W79 11 and 12 and W84 15. The file has no line for the question, like those.
- **12:** in a survey also beside *Narset, Parter of Veils* and *Leovold, Emissary of Trest*. It is the wide form of W53 06.

**06, 07, 10, 11 and 12 have one pattern: the engine knows a prohibition when the event happens, but not when it asks whether a cost can be paid or a choice may be made.** The survey played about 600 such games. Right there: "unless you sacrifice", ward, *Yasharn, Implacable Earth*, *Angel of Jubilation*, costs of -1/-1 counters, offered casts under *Rule of Law*, and costs whose event is replaced.

## Known faults that are wider

- W62 07 (the player view cannot pay when an enters payment is made): in a survey also *Primal Adversary* and *Spectral Adversary*.
- W69 12, connive beside *Library of Leng*: in a survey also *Raffine's Informant*. W69 13, the player view stops: also *Silvan Reveler, Civilized Scholar, Lord Windgrace* and *Seasoned Pyromancer*.
- W73 08: in a survey also *Nameless Race* and *Minion of the Wastes*, and beside *Everybody Lives!* and *Flare of Fortitude*.
- W77 01, *Lich* and replaced draws: also *Abundance*. W77 14 and the note of W83, the order of effects for tokens: also *Stridehangar Automaton* and *Draconic Visitor*. W82 06: also *Angel of Vitality* and *The Wind Crystal*.
- W81 05: *Changeling Hero* returns the creature without the effects for entering tapped. W73 04: also cloak and manifest dread, and *Weathered Runestone*. W87 07 to 11: *Kinbinding* counts a bestowed spell as a creature.
- W86 16, mana in any combination of colors: also *Gwenna, Eyes of Gaea, Flamebraider* and *Smokebraider*.

## Played, and right

Creatures, types and colors that a card has only by an effect (about 7,900 cards with a game); 66 ways to enter beside 54 effects; 545 cards with a question and about 39,000 wrong answers, where only 08 of this wave and 21 of W96 took a "no" or a wrong name; costs, bans and land plays of permanents read as they are now (about 1,400 cells); what happened this turn (more than 750 games) apart from 05; keyword, shield, stun and finality counters (about 700 games) apart from 04 and 06; about 700 games on values and identity; 33 battles beside other cards (more than 600 games) apart from 14 and 18; about 2,600 permanents, Auras and lands that one player owns and another controls (about 6,600 pairs of games).

The survey of the keywords is not complete: it reached about half of them, and the others follow in W98.

## Not decided

- ***The Jolly Balloon Man* copies a creature with devoid** (*Kozilek's Pathfinder*): the token is red. 707.9d speaks only of types "in addition", and no ruling decides it.
- ***Lich* with a used *Words of Worship*:** *Healing Salve* gives three draws, the first becomes a gain of 5 life, and *Lich* turns this gain into draws again. 614.5 seems to forbid that *Lich* applies twice to one event.
- **Proliferate accepts a permanent or a player without a counter.** Nothing happens to them, so there is no file.
