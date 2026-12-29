# Ninety-first wave of host B (W91)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Nine surveys without new cases.

The surveys played: the mechanics of the sets of 2026; ability words, votes and group keywords; uncommon rulings from April 2018 to May 2023 in six lists (about 980 rulings played); and the steps inside one resolution. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Structural Assault destroys Portable Hole, Grizzly Bears comes back at once, and the damage destroys it | 610.3, 608.2c | it comes back after the damage | Disenchant |
| 02 | Muck Drubb takes all three targets of Seeds of Strength, which are the same Grizzly Bears | 115.9c, 115.7a | only one target changes | Giant Growth |
| 03 | Llanowar Elves is tapped for the teamwork of Beast Mode, and two Forests pay the mana | 702.194a, 601.2h | player view only, **stops**: `EventApply` | Grizzly Bears |
| 04 | Patient Instructor recruits, Library of Leng puts the discarded card on top of the library, and there is no token | 701.70a, 701.9c | a token | the card goes to the graveyard |
| 05 | Cloudshift on Banisher Priest: Soul Warden comes back first and sees the Priest return | 610.3, 608.2c | it comes back last | Soul Warden on the battlefield |
| 06 | Each player controls Laboratory Maniac and draws four cards from a library of three, and the active player wins | 121.2c, 104.1, 104.2b | the other player wins | one Maniac |
| 07 | Kozilek, Butcher of Truth is sacrificed beside Hushbringer, and its ability still shuffles the graveyard into the library | 603.6c | nothing happens | no Hushbringer |
| 08 | Swords to Plowshares exiles Rampaging Ferocidon, and its controller gains 3 life | 608.2c, 611.3b | no life | Hill Giant |
| 09 | Crib Swap exiles Mondrak, Glory Dominus, and its controller creates only one token | 608.2c, 611.3b, 614.1a | two tokens | Generous Gift |
| 10 | Crib Swap exiles Soul Warden, which does not see the new token enter | 608.2c, 603.6a | it triggers | Generous Gift |
| 11 | Lightning Bolt destroys the Grizzly Bears that blocks Gloom Sower, and its controller still loses 2 life | 608.2h, 509.3d | no life is lost | no Bolt |
| 12 | Murder destroys the blocked Plague Wight, and the Craw Wurm that was blocking it still gets -1/-1 | 608.2h, 509.3c | nothing happens | no Murder |
| 13 | Immovable Rod takes all abilities of Holy Strength, which goes to the graveyard | 303.4c, 704.5m, 702.5a | it stays attached | Disenchant |

**Please take 08 to 10 first, then 01 with 05, 11 with 12, 03, and then the rest.** 08 to 10 happen with the most ordinary removal.

## The steps inside one resolution: 08 to 10, 01 and 05

A spell follows its instructions in the order written (608.2c). When the first step has taken a permanent away, its effects have ended before the next step begins.

- **08 to 10: what one step exiles, or returns to a hand or library, still acts during the next step.**
  - Life: also *Oust*, the minus abilities of *Ajani Unyielding* and *Ajani, Inspiring Leader*, *Swords to Plowshares* on the own *Rhox Faithmender* (the life is doubled), *Vapor Snag* and *Anguished Unmaking* on *Platinum Emperion* (no life is lost).
  - Damage: *Ashes to Ashes* on *Angrath's Marauders* deals 10 and not 5. In a survey also *Extended Absence*.
  - Tokens and counters: in a survey also *Ravenform, Resculpt, Gild, Angelic Ascension* and *Aether Mutation* on *Mondrak*, and *Ruinous Intrusion* on *Doubling Season, Primal Vigor* and *Solemnity*.
  - Triggers: also *Ravenform* on a *Soul Warden* of B; in a survey *Secure the Scene* on *Impact Tremors* and on *Torpor Orb*, which still stops the trigger.
  - **Right:** the permanent is destroyed (*Generous Gift, Pongify, Sever Soul, Divine Offering*), sacrificed, or exiled with others by a mass effect (*Descend upon the Sinful*). Draws (*Cryptic Command* and *Oblation* on *Notion Thief*), a search (*Path to Exile* on *Lotus Cobra*), a manifested card (*Reality Shift*), *Curse of the Swine*, and "whenever you gain life" (*Vito, Archangel of Thune*). In a survey also *Hardened Scales* and power and toughness.
- **01 and 05: a card exiled "until this leaves the battlefield" comes back only after the whole spell.**
  - Also *Cryptic Command*, which returns *Banisher Priest* and taps all creatures; *Austere Command* on *Banishing Light* and *Banisher Priest*; *Victimize* that sacrifices the Priest; and *Essence Flux, Ephemerate, Momentary Blink, Ghostly Flicker* and *Displace*.
  - **Right:** one single instruction (*Disenchant, Planar Cleansing, Damnation*), and *Oblivion Ring*: it has a trigger, so its card comes back after the spell.
- **Right in the same kind of game:** *Austere Command* destroys first *Shielded by Faith, Ensoul Artifact, March of the Machines, Rest in Peace, Grave Pact, Humility* or *Anointed Procession* and then the creatures; *Prismari Command* and *Kolaghan's Command* with *Urza's Armor*; the order of repeated modes in *Moment of Reckoning*.

## Combat: 11 and 12

- **11:** also *Nessian Boar* and *Assembled Alphas* (*Unsummon*); in a survey *Vicious Battlerager* and *Meglonoth*, which blocks. The own part of the ability happens. The ruling of *Gloom Sower* (2020-06-23) is this game.
- **12:** also with two blockers, and *Battle-Scarred Goblin*. The ruling of *Plague Wight* (2019-01-25) is this game.
- **Right:** the activated ability of *Vortex Elemental* after *Unsummon*. In a survey "whenever a creature blocks" (*Carnage Gladiator*), triggers for attacks, damage and entering, and the source itself killed (*Meglonoth, Assembled Alphas*).

## The other faults

- **02:** also *Common Bond*. In a survey *Torchling* changes all three targets, which is right.
- **03:** with one Forest the native engine stops too (`event_apply`); the answer must be `cannot_pay`. In a survey also *Go Nuts!* and *Team Tactics*, with *Elvish Mystic, Manakin, Palladium Myr*, and *Grizzly Bears* under *Cryptolith Rite*. Right: *Birds of Paradise*, mana by hand, and other costs that use a mana creature or land (*Natural Order, Lethal Sting, Swallow Whole, Guardian of the Great Door, Fear of Isolation*).
- **04:** in a survey also *Great Gilded Boat* and *Sound the Trumpets*. *Vohar* and *Civilized Scholar* are right there.
- **06:** the player who draws last wins. In a survey also *Wheel of Fortune, Windfall, Magus of the Wheel*, *Jace, Wielder of Mysteries*, and three players. Right: *Platinum Angel*, and a draw when nobody has a Maniac.
- **07:** also *Emrakul, the Aeons Torn* and *Worldspine Wurm*. The ruling of *Hushbringer* (2019-10-04) names this case. Right: discarded, and *Darksteel Colossus*.
- **13:** also *Control Magic* (the creature goes back, the Aura stays); in a survey *Pacifism* and *Flight*. The ruling of *Immovable Rod* (2021-07-23) is this game. Right in the survey: the Rod on an Equipment, on *Tarmogoyf* and on a Saga.

## Known faults with new cards

- **W69 15, Hushbringer, is much wider:** it stops "whenever you sacrifice" for each creature that is sacrificed. Own: *Korvold, Fae-Cursed King* with *Ashnod's Altar*. In a survey *Mayhem Devil, Juri, Bloodbriar, Thraximundar* and four more.
- W86 19, protection from a mana value and X: *Reaver Titan* refuses *Banefire* with X = 6 (own).
- W71 11: *Emperor Crocodile* stays when *Cloudshift* takes the only other creature away for a moment (own); *Tethered Griffin* (survey).
- W59 04 and W75 03: populate stops on a token of *Voice of All, Primal Clay* or *Meddling Mage* (survey).
- W58 04: *Prince of Thralls* refuses each host for the Aura that it returns (survey).
- W55 02: *Living Death* refuses each answer for the devour of *Bloodspore Thrinax* (survey).
- W84 08: *Stifle* and *Strionic Resonator* cannot target the trigger that raises the speed (own).
- W69 13: the player view stops with *Library of Leng* also for *Vohar, Civilized Scholar* and *Lord Windgrace*. W74 14: *Weaponcraft Enthusiast*. W85 16: *Gideon Blackblade*. W82 06: *Knight of Dawn's Light* (surveys).
- W74 12: *Volrath, the Shapestealer* copies *Chainer, Nightmare Adept* twice, and the ability is refused the second time (survey). W77 02: *Nexus of Fate* beside *Rest in Peace* (survey).

## What is right

- **Mechanics of 2026** (survey): power-up, empower Jace, storied, strange new worlds, seek out, battlefront, infusion, disappear, beam me up, prepare, face a dilemma, Federation, stowage, nosh, renew, cosmic awareness. Own: repartee.
- **Ability words and group keywords** (survey): populate, fabricate, soulshift, undying, persist, wither, infect, kinship, votes, join forces, tempting offer, demonstrate, parley, undaunted, encore, melee, dethrone, battalion, enrage, annihilator, morbid, raid, revolt, formidable, rally, radiance, forecast, grandeur, sunburst, converge, bloodthirst, multikicker, bolster, detain, imprint, ingest, regenerate, landwalk.
- **Own:** max speed (*Vnwxt, Racers' Scoreboard, Muraganda Raceway, Far Fortune, Slick Imitator*, also with *Humility, Donate* and *Clone*), *Demonic Pact* over several turns, the Seasons, "choose both instead" with a commander, and an opponent who chooses among too few cards.
- **The sweep** of every second landed permanent through four short turns is complete: about 5,500 permanents in each turn, nothing new.

## Not decided

- *Cackling Counterpart* on *Parcel Myr* beside *Academy Manufactor*: which tokens appear.
- *Tempt with Glory* accepted by a player without a creature; snow swampwalk under *Quagmire*.
