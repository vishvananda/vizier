# Hundredth wave of host B (W100)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Seven surveys without new cases.

Four surveys follow finds of W99: a commander moved by every kind of landed card, cost changes for every form of a cast, a replacement effect that asks in the middle of a resolution, and the point of view of static effects while another player was the last to act. Three played official rulings of single cards that no earlier list had: 720 of 6,819, the most special ones first.

Each reported fault was checked again with other scripts. "Own" marks these games; the other widths come from the surveys.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| File | What must happen | Rules | Engine | Right |
|---|---|---|---|---|
| 01 | Voyage's End returns the commander of A, and A puts it into the command zone and scries | 903.9b | nobody is asked; the commander is in the hand | Unsummon |
| 02 | Recoil returns the commander of A, and A puts it into the command zone and discards Grizzly Bears | 903.9b | A is asked, but the answer is lost: the commander is in the hand | the same creature, not a commander |
| 03 | Zoyowa's Justice is cast on the commander of A, A puts it into the command zone, and their library of lands has nothing to discover | 903.9b, 701.57a | the answer is lost: the commander is shuffled away and discovered | the same creature, not a commander |
| 04 | A mills four cards with Stream of Thought, chooses their commander in the graveyard and puts it into the command zone | 903.9b | the first question comes again, without end; the player view stops | Grizzly Bears chosen |
| 05 | Paradoxical Outcome would return the commander of A, A puts it into the command zone, and A draws no card for it | 903.9b, 614.6 | A draws a card | A lets it go to the hand |
| 06 | A cannot cast Reckless Wurm for its madness cost with two lands, because the Ruby Medallion belongs to B | 109.5, 601.2f, 702.35a | accepted: the Medallion of B helps A | without a Medallion |
| 07 | A casts the foretold Augury Raven for one Island beside Sapphire Medallion | 406.3a, 601.2f, 702.143a | refused (`cannot_pay`) | two lands without the Medallion |
| 08 | A casts the foretold Augury Raven for two lands, and Thalia, Guardian of Thraben does not make the creature spell cost more | 406.3a, 601.2f, 702.143a | refused (`cannot_pay`): it is taxed | without Thalia |
| 09 | Hidden Dragonslayer is turned face up with power 3, and its ability triggers only once beside Delney, Streetwise Lookout | 702.37b, 603.2d | it triggers twice: the power before the megamorph counter is read | without Delney |
| 10 | Control Magic enters on Setessan Champion of B, and its constellation ability triggers for A | 603.6a | it does not trigger | Setessan Champion of A |
| 11 | Xu-Ifit, Osteoharmonist returns Diregraf Ghoul without abilities, and it enters untapped | 614.12 | it enters tapped | Walking Corpse |
| 12 | Sower of Temptation dies while A controls Zulaport Cutthroat with it, and the Cutthroat triggers for A | 603.10a | the trigger is lost | Grizzly Bears of A die |
| 13 | A puts Gemrazer and Grizzly Bears, one mutated creature, on the bottom of the library for Misleading Motes | 730.3, 401.4 | the engine stops (`event_apply`) | the top of the library |
| 14 | B cannot choose Tatterkite, which cannot have counters put on it, for Agitator Ant | 101.2, 614.17 | accepted, and it is goaded without a counter | Hill Giant |
| 15 | Machine God's Effigy is a copy of History of Benalia, a creature with Opalescence, and enters without a lore counter | 714.3a, 707.2 | it enters with a lore counter and makes a Knight | a copy of Hill Giant |
| 16 | Electrolyze deals 2 damage to B, and A draws a card | 608.2c, 109.5 | B draws the card | a creature as the target |

**Order.** **16 first:** *Electrolyze* aimed at an opponent makes the opponent draw, in any ordinary game. **Then 07 and 08** (with 12 and 13 of W99: the cost of foretold and face-down cards) and **06** (madness and miracle, with W80 02 and 03). **Then the commander family, 01 to 04 with 01, 06 and 07 of W99**, which look like one cause, and 05. Then 12, 10, 13 (the engine stops), 09, 11, 15 and 14. 10 and 12 of W98, 13 of W97 and the older items stay before 12.

## The width of the faults

- **01 to 04, and 01, 06 and 07 of W99, look like one cause: the resolution asks something else after the commander has moved.** 01, never asked: in a survey also *Fading Hope, Horses of the Bruinen, Sea God's Revenge, Ephara's Dispersal, Perilous Voyage, Withdraw, String of Disappearances, Absorb Identity, Jace's Ruse, Ral's Dispersal, Grasping Current, Rhythmic Water Vortex, Stockpiling Celebrant* and *Anchor to the Aether*. Right: *Unsummon* (own), *Into the Roil, Turn into a Pumpkin, Tolarian Geyser, Boomerang*.
- **02:** in a survey also *Serum Snare, Calamitous Tide, Proctor's Gaze, Baral's Expertise, Press the Enemy, Dinrova Horror, Unnerving Grasp* and *Failed Fording*.
- **03:** when A declines the card that they discover, the engine stops (`invalid_in_flight_cursor`, own). When A casts it, the commander is cast from the library.
- **04:** when A chooses nothing the second time, the four cards are milled again (survey).
- **05:** also *Nurturing Pixie* (it gets a counter) and *Faerie Slumber Party* (two tokens), both own. In a survey also *Elixir, Wanderwine Farewell, Foul Renewal* and *Morgue Burst*. It is the family of W49 03, where unearth exiles the creature.
- **06: "you" and "your opponents" are exchanged in the cost of madness and miracle.** Own: a *Ruby Medallion* of A does nothing; *God-Pharaoh's Statue* of A makes *Basking Rootwalla* cost {2}, that of B does not; *Devastation Tide* for its miracle cost is helped by the *Sapphire Medallion* of B and not by that of A. In a survey also *Grand Arbiter Augustin IV, Animar, Heartless Summoning, Stone Calendar, Doc Aurlock, Boreal Elemental, Elderwood Scion, Icefall Regent* and *Aven Interrupter*; *Terror of the Peaks* (its own controller pays 3 life), *Sami, Wildcat Captain* (granted affinity), *Charix, the Raging Isle, Tithe Taker* and *Paladin Class*. The engine takes the player who passed last as the caster, also with three players. **W80 02 and 03 are symptoms of this.** Right: effects for all players (*Thalia, Sphere of Resistance*), cascade, *Electrodominance*, the +1 of *Chandra, Torch of Defiance*.
- **07 and 08 have the cause of 12 and 13 of W99: the cost is computed from the blank face-down card.** Foretelling is far more common than *Praetor's Grasp*. In a survey also the other Medallions, *Nightscape Familiar, Goblin Electromancer, Baral, Animar*; the taxes of *Gloom* and *Chill* are lost; *Herald of Kozilek* helps a red card; *Ancient Ziggurat* and *Unclaimed Territory* refuse a creature; *Party Thrasher* gives convoke to a creature. A card under *Shelldock Isle* is taxed too.
- **09:** in a survey also *Den Protector, Ainok Survivalist* and *Guardian Shield-Bearer*. The ruling of *Delney* (2024-02-02) says that the power after turning up counts.
- **10:** in a survey also *Mind Control, Hypnotic Siren, Persuasion* and *Volition Reins*, and *Eidolon of Blossoms, Doomwake Giant, Ajani's Chosen, Underworld Coinsmith* and *Grim Guardian*. The ruling of *Hypnotic Siren* (2013-10-17) describes it.
- **11:** in a survey also *Gutterbones, Dread Wanderer, Geralf's Messenger, Polar Kraken, Cult Conscript* and *Baloth Prime*. Right: *Diregraf Ghoul* cast beside *Humility* (own). W54 05 (a token copy beside *Humility*) looks like the same cause.
- **12:** in a survey also *Cruel Celebrant*; when A sacrifices *Sower of Temptation* or *The Akroan War*, the triggers of a stolen *Korvold, Fae-Cursed King, Mazirek, Kraul Death Priest, Juri, Master of the Revue* and *Mayhem Devil* are lost or go to B. The ruling of *The Akroan War* (2020-01-24) describes it.
- **13:** in a survey also a melded *Chittering Host*, and *Uneasy Partings, Dire Downdraft, Run Ashore* and *Banishing Stroke*.
- **14:** also beside *Solemnity* (own): *Hill Giant* gets no counter and must attack. In a survey also *Melira's Keepers* and *Blightbeetle*. The ruling (2020-04-17) says that such a creature cannot be chosen.
- **15:** in a survey also *The Eldest Reborn* and *The Birth of Meletis*, *Imposter Mech*, and copies of *Gideon Blackblade* with loyalty counters. The ruling of *Machine God's Effigy* (2022-10-14) describes it.
- **16:** the player who is the first target draws, also when a creature is the second target; with B as the second target A draws (own). In a survey the same when B casts it at A, and with three players nobody draws. The landed cases of *Electrolyze* name a creature first. Right, with the same kind of text: *Zap, Ember Shot, Playful Shove, Flick a Coin, Pyrrhic Blast, Tweeze, Lightning Helix* and others.

## Known faults that are wider

- **W64 01 and W81 09:** also *Nantuko Tracer* and *Dukhara Scavenger*. **W64 02**, "top or bottom": also *Trip Up, Uneasy Partings, Riverwalk Technique, Dire Downdraft, Return to the Sewers, Swat Away, Run Out of Town, Misleading Motes* and *Jailbreak Scheme*. **06 of W99:** also *Faerie Impostor, Loyal Gryff, Ambrosia Whiteheart* and *Indoctrination Attendant*. All from a survey.
- **W91 01:** also *Aerial Assault, Blood Curdle, Collective Effort* and *Dire Tactics*. **W97 11:** also *Black Widow, Cyclone Sire, Wall of Resurgence* and *Noyan Dar, Roil Shaper*. **W74 13:** *Dance of the Skywise* on *Willbender*. **W75 08:** *Encroaching Mycosynth*. **W97 17:** *Mr. Spock*. All from a survey.
- **W85 16**, an effect in layer 4 of an ability that is lost in layer 6 (613.6): also in the other direction, *The Warring Triad* with *Turn to Frog* and an empty graveyard becomes a creature (own). In a survey the same with *Nylea, God of the Hunt, Erebos, God of the Dead, Purphoros, God of the Forge* and *Heliod, Sun-Crowned*, and with *Humble* and *Polymorphist's Jest*, whose ruling describes it. **W57 06:** also cards that *Vannifar, Evolved Enigma* cloaks.
- **W79 05**, two cards exiled face down by one permanent: also *The Creation of Avacyn* with *Strionic Resonator*, from a survey.
- **W35 16**, two counter replacements and a later instruction: also *Knockout Maneuver*. **W79 10**, *Library of Leng* and a discarded hand: also *Wheel of Fortune, Windfall* and *Dark Deal*. **W69 13** (player view): also *Blightning, Rakdos's Return, Smallpox, Kolaghan's Command* and *Stupor*. **W97 20** (player view): also a miracle card that is discarded. **W92 01:** also *Char*. **W77 02:** also when milled, discarded or countered. All from a survey.

## What was right

- **A commander that is moved:** 381 cards with a complete result in 72 groups. Everything that dies, is exiled, returned at once, countered or stolen is right, also the tax and the damage of 21 points, apart from 01 to 05 and the known families.
- **Cost changes:** 42 cards that change costs with 51 forms of a cast, about 2,400 games. Adventure, split, modal, prototype, face down, overload, escape, flashback, plot, airbend, warp and the others are right apart from 06 to 08.
- **A question in the middle of a resolution**, about 850 games: dredge, miracle, *Words of War, Library of Leng*, two damage doublers, two Umbras and choices as a permanent enters, each before draws, discards, scries or searches: every question came once, apart from the known families.
- **Point of view**, about 1,000 games apart from 06: prohibitions, grants, mana that may be spent as another color, payments for ward, and triggers during casts by madness, miracle, suspend, rebound and *Wild Evocation*.
- **Rulings of single cards:** 648 of 720.

## Not decided

- ***Duplicant* and a melded or merged permanent:** its controller chooses which of the exiled cards is the last one (712.21b, 730.3b, ruling of 2020-08-07). In a survey nobody was asked, and *Duplicant* always took the same card. There is no file, because the form of the answer is open.
- ***Aligned Hedron Network* with *March of the Machines* and *Glorious Anthem*** is a loop that nobody can end, so the game is a draw (104.4b). The engine stops with "stack settlement exceeded the automatic command limit".
- **"If you do" after a commander that went to the command zone** (*Mirkwood Nurturer*): the reward still comes. 608.2c and 614.6 can be read in both ways, so there is no file.
