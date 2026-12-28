# Seventy-seventh wave of host B (W77)

28 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B62`. An attack without new cases.

The other 193 examples of the Comprehensive Rules were played with real cards, from rule 101 to rule 903. Beside them pairs of replacement effects for the same event were surveyed: life, draws, damage, counters, tokens, mana, graveyard and exile, tapped and untapped. Each reported fault was checked again with other scripts and other cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Lich turns the life of Revitalize into three draws, and A dredges Life from the Loam for the first one | 616.2, 614.11, 702.52a | **the game stops**: `invalid_resolution_effect` | Chaplain's Blessing |
| 02 | A discards Darksteel Colossus beside Rest in Peace and chooses to shuffle it into the library | 616.1, 614.1a | nobody is asked, the Colossus is exiled | Legacy Weapon that is destroyed |
| 03 | Between Archelos, which is untapped, and Kismet, A lets Grizzly Bears enter tapped | 616.1, 614.1c | nobody is asked, the Bears enter untapped | a land that is played |
| 04 | Two attackers with trample assign one damage each to Grizzly Bears and five each to B | 510.1e, 702.19b | refused: `illegal_combat_damage_assignment` | one of them assigns two, the other none |
| 05 | Chameleon Colossus has power -1, so its ability gives +0/+0 | 107.1b, 107.3 | it becomes a -2/3 | power 4 |
| 06 | Redirect gives the two damage of Arc Trail to Llanowar Elves and the one damage to Grizzly Bears | 115.7e, 115.7d | refused: `chosen target is not eligible` | two new targets |
| 07 | Awe Strike prevents the combat damage of Craw Wurm, and beside Sulfuric Vortex B gains no life | 615.5, 614.1a | B gains 6 life | damage that is not combat damage |
| 08 | Pyromancer's Goggles gives two red mana with Mana Reflection, and both copy Lightning Strike | 106.6a, 603.7 | one copy | the Goggles alone |
| 09 | A pays the two Phyrexian symbols of Zopandrel with one Forest and 2 life | 107.4f, 602.2b | refused: `cannot_pay` | two Forests |
| 10 | Obeka gives A an additional upkeep, and there A cannot pay for Slaughter Pact and loses | 603.7b, 500.10, 503.1a | nothing happens in the additional upkeep | Bitterblossom |
| 11 | Cloudshift exiles the only other creature for a moment, and Emperor Crocodile is sacrificed | 603.8 | the Crocodile stays | the other creature goes to the hand |
| 12 | Hurricane kills A and Exquisite Archangel at once, and A chooses exile for the Archangel | 704.3, 616.1 | nobody is asked, the Archangel goes to the graveyard | the Archangel survives the damage |
| 13 | B puts a -1/-1 counter on Craw Wurm, and A lets Vorinclex double it before Winding Constrictor adds one | 616.1, 122.6 | nobody is asked, four counters, the Wurm dies | Doubling Season in the place of Vorinclex |
| 14 | A applies Xorn before Academy Manufactor, and one Treasure becomes six tokens | 616.1, 111.1 | nobody is asked, four tokens | two Xorns |
| 15 | Persist returns Craw Wurm, and A lets Doubling Season double the counter before Winding Constrictor adds one | 616.1, 122.6a | nobody is asked, four counters, the Wurm dies | Endless One |
| 16 | Soulfire Eruption with B as its only target exiles the top card of the library of A | 109.5, 608.2f | the card comes from the library of B | a creature as the target |
| 17 | Dark Impostor exiles Sisters of Stone Death, and with the ability of the Sisters it finds no exiled card | 607.2a, 607.5 | A can put the Sisters onto the battlefield | Sisters of A beside the Impostor |
| 18 | Quirion Elves chose red, and as a copy of Voice of All they have no protection from red | 607.5a, 607.2d | Shock cannot target them | the Elves chose another color |
| 19 | Rune of Flight is on Colossus Hammer before the Hammer is attached, and Grizzly Bears has flying | 613.7a, 613.7e | Hill Giant can block | the Rune comes after the attachment |
| 20 | Two Bishops of Binding die at once, and Soul Warden sees Grizzly Bears return at the same time | 610.3d, 603.6a | the creatures return one after the other, B gains one life less | Soul Warden was exiled first |
| 21 | Fiend Hunter dies, and beside Worms of the Earth Dryad Arbor stays in exile | 614.17, 101.2 | Dryad Arbor returns | Silkwrap |

**Please take 01 first,** because the game cannot go on. Then 13, 14 and 15 with 02 and 03: they are one theme, "two effects change one event, and the player is not asked", and each of them changes the result of ordinary games.

## How wide each fault is

**01:** also *Healing Salve*, and also with *Abundance* in the place of the dredge card. The stop comes when *Lich* replaces a gain of life and one of the draws can be replaced in turn by a choice. *Stream of Life*, lifelink, *Words of Worship*, *Notion Thief*, and *Revitalize* without a dredge card are right.

**02: the owner is asked only when a permanent is destroyed or dies with toughness 0.** Nobody is asked for a discard, a sacrifice (*Diabolic Edict*), a mill, and *Nexus of Fate* that resolves. The card is always exiled. Also *Progenitus* and *Legacy Weapon*, and also with *Leyline of the Void*. The same for *Kalitas, Traitor of Ghet* beside *Rest in Peace*, when a creature is sacrificed as an effect or as a cost; for a death in combat the question comes.

**03: only a land that is played asks.** *Spelunking* is the same as *Archelos*, and *Diregraf Ghoul* and a second *Archelos* that is tapped are the same as *Kismet*. Also a land that a search puts onto the battlefield, a creature that returns from the graveyard or from exile, and a token. Rulings of both cards name it.

**04:** each attacker for itself needs lethal damage, and the damage of the other attacker does not count. With two and two, or two and none, it is right.

**05: a negative power as X is used as a negative number.** Also *Yew Spirit, Rush of Blood* and *Overwhelming Stampede*; and *Call for Blood* makes the target larger. *Berserk* and *Essence Harvest* are right. The first example of rule 107.1b is this card.

**06:** also when the first target is new and the second is the old first one. The other order, first the old second one and then a new one, is accepted: the first choice is checked against the old second target. It is the example of rule 115.7e. Also for a copy with *Twincast*.

**07:** also *Tainted Remedy*. *Rhox Faithmender* and *Erebos, God of the Dead* are right in the same place. Also *Candles' Glow* and *Intervention Pact*.

**08:** a ruling of the Goggles names it.

**09:** also 4 life without a Forest, and also *Lashwrithe* and *Spellskite*. Spells are right (*Dismember* by hand). With automatic payment the two boundaries pay differently here, native with life and the view with mana, and both ways are legal.

**10: "the next upkeep" is only found in the beginning of a turn.** Also *Archangel Avacyn*, which must be transformed there, and *Xenic Poltergeist*, whose effect must end there. With *Sphinx of the Second Sun* it is the same, also for rebound.

**11: a state that is true only while something resolves triggers nothing.** Also *Dandân* with *Ghostly Flicker* on the only *Island*, and *Tethered Griffin* with its only enchantment. The rule says it, and a ruling of the Crocodile names it.

**12:** also when the Archangel is stolen. With two of them A is asked which effect applies, and then both go to the graveyard. A ruling names it. The file answers with 1 for exile; no other effect asks this question, so the form of the answer is open.

**13: an effect with "if you would put" is never one of the choices.** Also *Vorinclex* and *Lae'zel, Vlaakith's Champion* of the same player with *Hardened Scales, Conclave Mentor, Winding Constrictor, Pir, Kami of Whispered Hopes, Corpsejack Menace* and *Branching Evolution*: four counters and no question, where three are possible too. For a creature that enters (*Endless One*) the question comes, also with these two cards. Rulings of *Vorinclex* and *Hardened Scales* name it.

**14: two effects for tokens never ask.** Also *Academy Manufactor* with *Peregrin Took* (four tokens or six) and with *Worldwalker Helm*, *Doubling Season* with *Peregrin Took*, and *Divine Visitation* with *Chatterfang*. A ruling of the Manufactor says that "some number" of Treasures becomes that many of each.

**15: the counters come from another card than the creature.** Also undying (*Young Wolf*, *Mikaeus, the Unhallowed*, *Undying Evil*), *Feign Death, Evil Reawakened* and *Master Biomancer*. W35 15 is the same for the counters that a creature gives itself, and *Endless One* is right now.

**16:** also with B named first and a creature second. With the creature first it is right.

**17:** the ability that returns the card is linked to the first ability of the Sisters and not to the ability of the Impostor.

**18:** also the example of rule 607.5a: *Vesuvan Doppelganger* is *Voice of All* (blue), then becomes *Quirion Elves* and gives blue mana.

**19:** the example of rule 613.7a.

**20:** also two *Silkwraps* that *Akroma's Vengeance* destroys.

**21:** also *Faceless Butcher*, that is, the cards with two abilities. *Banisher Priest, Silkwrap* and *Flickerwisp* leave the land in exile.

## Known faults that were met again

- W34 27 also with *Tainted Remedy* and *Plague Drone* beside *Rhox Faithmender, Angel of Vitality* and *Alhammarret's Archive*: nobody is asked, and the life is always doubled first. Rulings of both name it.
- W72 10 to 12 with *Yeva, Nature's Herald*: *Leafcrown Dryad* can be cast with bestow at any time, although an Aura is no green creature spell (702.103d). Here a play that is not legal is accepted.
- W76 10 with *Garruk's Horde* and *Lumithread Field*. W67 19 with *Melek, Izzet Paragon* and *Chop Down*: only the view refuses.
- W66 15 with *Past in Flames* and *Snapcaster Mage* on *Fire // Ice*. W58 08 with *Meddling Mage* and *Wear // Tear*.
- W67 07 and 08 with *Dimir Doppelganger* as *Jushi Apprentice*. W57 04 with *Spirit Water Revival*.
- W55 02 and 07 with *Victimize* and *Sutured Ghoul*. W53 06 with *Psychic Vortex* and *Omen Machine*.
- W71 07 with *Svogthos, the Restless Tomb* and *Humility*. W58 13 with *Arbiter of the Ideal* and *Voice of All*.
- W65 02 and W70 09 with *Brisela, Voice of Nightmares* as a melded commander: the return to the hand asks nothing, and the bottom of the library stops the game.

## Checked and right

- Two effects for the same damage (*Furnace of Rath, Gratuitous Violence, Torbran, Thane of Red Fell, Urza's Armor, Sulfuric Vapors*) and for the same draw (*Alhammarret's Archive, Notion Thief*) ask. Two effects for the mana of a land (*Naked Singularity, Infernal Darkness, Reality Twist, Ritual of Subdual*) allow both colors.
- Names of the second half for *Pithing Needle, Meddling Mage, Cranial Extraction, Cabal Therapy* and *Thought Hemorrhage*: flipped, split, two-faced cards and cards with an Adventure.
- Lands that have no color to give (*Command Tower, Exotic Orchard, Reflecting Pool, Meteor Crater*) can be tapped for no mana.
- Most of the 193 examples were right with every variant that was tried: among them linked abilities of *Arc-Slogger* and *Necrotic Ooze*, layers and switched power (*Windreaver, Gray Ogre, Honor of the Pure*), state triggers, delayed triggers of *Phantasmal Mount* and *Merieke Ri Berit*, attacking and blocking restrictions, and kicked and bestowed spells.

## Doubtful

- *Inscription of Abundance* with "no" for the kicker and two modes: the engine takes both modes and the kicker cost. Is the answer refused, or does it count as kicked?
- *Rain of Gore* beside *Awe Strike*: who loses the life?
- *Voice of All* (blue) that becomes a copy of another *Voice of All* keeps protection from blue. Rule 607.5a can be read both ways.
