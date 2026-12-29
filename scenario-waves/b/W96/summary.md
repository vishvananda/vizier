# Ninety-sixth wave of host B (W96)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Fifteen surveys without new cases.

Each survey played one theme that follows an earlier find: piles, bids and rounds of choices, card names, abilities that look back in time, triggers at a moment when nobody has priority, cards with two parts, one object in two roles, attaching, the borders between steps, later steps after a replaced event, melded and merged permanents, timestamps that change, two replacement effects for one event, effects on cards outside the battlefield, choices that the rules give to a player, and a map of the questions that a permanent asks as it enters. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Nikya of the Old Ways forbids noncreature spells, and Peer Review, the prepared sorcery of Fatehold Chronologist, cannot be cast | 722.3, 601.3e | it can be cast | without Nikya |
| 02 | Nevermore names Fatehold Chronologist, and its prepared sorcery Peer Review can still be cast | 722.3, 722.5, 601.3e | it is refused | Nevermore names another card |
| 03 | Disruptor Flute names Wear, and Wear // Tear, cast fused, costs {3} more | 709.4d, 702.102b | it costs the normal price | the Flute names Shock |
| 04 | Dodecapod enters instead of being discarded to Balance, and Balance then counts it and B sacrifices it | 608.2c, 614.6 | it is not counted and stays | Dodecapod was there before |
| 05 | Brallin was stolen with Act of Treason, A discards a card in the cleanup step, and Brallin deals 1 damage to B | 514.1, 514.2, 514.3a, 603.2, 603.3a | nothing triggers | Control Magic |
| 06 | Rabid Bite is not in the graveyard yet when Angel of Deliverance deals the damage, so there are only three card types, and nothing is exiled | 603.4, 608.2n | the ability triggers | two card types |
| 07 | Murder destroys Brisela, and Zulaport Cutthroat triggers once | 712.21, 603.2c, 700.4 | it triggers twice | Craw Wurm |
| 08 | Glamer Spinners move a Cursed Role onto Craw Wurm, which has a Royal Role, and the moved Role stays | 303.7a, 613.7e, 704.5z | the Royal Role stays | the Royal Role was created first |
| 09 | Crown of the Ages attaches the bestowed Nyxborn Rollicker to Grizzly Bears | 702.103b, 701.3a | the cost is paid, and nothing moves | Holy Strength |
| 10 | A cast Yawgmoth's Will, and the card that A discards in the cleanup step is exiled | 514.1, 514.2, 614.6 | it goes to the graveyard | Rest in Peace |
| 11 | Ozai and Horizon Stone both change unspent mana, and A chooses that it becomes red | 616.1, 106.4 | nobody is asked | Ozai alone |
| 12 | Godhead of Awe is turned face up after Lignify was cast on Craw Wurm, and the Wurm is a 1/1 | 613.7f, 613.7a, 613.4b | it is a 0/4 | Godhead of Awe is cast |
| 13 | Poppet Stitcher transforms after Humility has entered, and the Soldier tokens are 3/3 | 613.7g, 613.7a, 613.4b | they are 1/1 | Poppet Stitcher is cast after Humility |
| 14 | Mirage Mirror becomes a copy of Concordant Crossroads, and the original goes to the graveyard | 704.5k, 707.2 | the Mirror goes | the Mirror is cast after the Crossroads |
| 15 | Release to the Wind exiles Grizzly Bears merged with Dreamtail Heron, and A may cast each of the two cards | 730.3c, 400.7 | both are refused | Grizzly Bears alone |
| 16 | Containment Priest exiles Hanweir, the Writhing Township, which enters by melding | 701.42a, 614.12 | it enters | Cloudshift |
| 17 | A chooses Thought Reflection before Phial of Galadriel and draws three cards | 616.1, 616.1f, 121.6 | nobody is asked | Teferi's Ageless Insight |
| 18 | A chooses Enduring Renewal before Eruth, and Grizzly Bears go from the library to the graveyard | 616.1, 616.1e, 121.6 | nobody is asked | without Eruth |
| 19 | A chooses Eligeth before Kenessos, and Opt draws two cards in all | 616.1, 616.1e | nobody is asked, always three | without Kenessos |
| 20 | Painter's Servant makes Stomp blue too, and Sapphire Medallion reduces its cost to {R} | 601.2f, 601.3e, 715.3a | it costs the full price | Volcanic Hammer |
| 21 | B must change the target of Lightning Bolt with Deflection and cannot decline | 115.7a | `cancel decision` is accepted, and the old target stays | Redirect, where "no" is allowed |
| 22 | Arcane Artisan makes a token that is a copy of the exiled Voice of All, and A chooses a color as it enters | 614.12a, 707.6 | the game stops (`invalid_in_flight_cursor`) | Hill Giant |
| 23 | Storm of Souls returns Voice of All, and A chooses a color as it enters | 614.12a, 608.2c | every answer is refused, and the player view stops | Living Death |

**Order.** 22 and 23 stop the game and belong to the family in the next section. **12, 13, 08 and 14 have one cause**, and 12 and 13 change ordinary games. Then 05, 10 and 06, then 07, 04, 21, 01 and 02, 17 to 19 with 11, 20 with 03, 15, 16, 09. 08 to 10 of W91 (*Swords to Plowshares, Crib Swap*), the umbra armor files of W93 (04, 05, 07) and 05 to 08 and 10 of W95 still come before all of these.

## The map of the questions as a permanent enters

05 to 08 of W95, W38 05, W55 02, W58 04 to 14, W82 02 and 22 and 23 of this wave have one pattern: a spell or ability puts a permanent onto the battlefield, the permanent asks its controller something as it enters, and the engine refuses each answer or stops. A sweep played 2,376 landed cards that put something onto the battlefield. 540 are right, 112 fail, 57 are undecided, and the general board of the sweep did not reach 1,667, so the lists are not complete. The numbers and the lists are from the survey; the cards marked "own" were checked again. "Fails" and a number mean the cards that failed in the sweep, and the same card worked with a permanent that asks nothing.

| What puts the permanent there | Asks for a color, a copy, 2 life | Asks what it devours |
|---|---|---|
| Returns a targeted card from a graveyard | right | right (*Zombify* own), but **fails** for 3 cards |
| Puts a card from the hand | right (*Show and Tell* own) | **fails**, 15 cards (*Show and Tell* own) |
| Search of the library | right | **fails**, 6 cards |
| Looks at the top cards, or reveals until | right, but *Dreamshaper Shaman* fails | **fails**, 16 cards |
| Exiles it and returns it at once | right (*Cloudshift* own), but **fails** with a +1/+1 counter (W82 02), also *Daydream* (own) and *Spaceshift* | **fails**, 31 cards (*Cloudshift* own) |
| Returns all cards or several | right (*Living Death* own), but **fails** for *Storm of Souls* (23) and *Magister of Worth* | **fails** (*Living Death* own) |
| "You may put it onto the battlefield", then "if you don't" or "otherwise" | **fails**: *Risen Reef* (W58 04), *Primal Surge* (W95 05), *Cosmic Rebirth* (own); *Matter Reshaper, Aid from the Cowl, Fishing Gear, Reason // Believe, Parcelbeast, Rulik Mons, Skyclave Invader, Fecund Greenshell* | not separated |
| A token that is a copy of a permanent | right (*Cackling Counterpart* own) | right (*Cackling Counterpart* own) |
| A token that is a copy of a card just exiled | **fails** (22): *Arcane Artisan* and *Sin, Spira's Punishment* (own), *Mordor on the March* | not separated |
| Face down, then turned face up | right | right |

What the map says for the repair:

- **Devour fails nearly everywhere except from a targeted card in a graveyard and for tokens.** It is the largest group, 88 cards, and *Chord of Calling, Green Sun's Zenith, Cloudshift, Ephemerate* and *Living Death* are in it. When the question of devour works after one instruction, it should be tried after each row of this table.
- **The answer `true` to "you may put it" and a second question do not go together** when the text goes on with "if you don't". The same words around the whole action are right (*Sun Titan*).
- Two permanents that ask at the same time are right on the native boundary, but the player view stops when both players put such a permanent with *Show and Tell* (W58 13).

## The width of the faults

- **12, 13, 08 and 14: the engine uses the time when a permanent entered, but the rules use a later moment.** 12, turned face up (613.7f): also *Magus of the Moon* after *Sea's Claim* on *Mutavault* (an Island, must be a Mountain). In a survey also *Harbinger of the Seas, Stormtide Leviathan*, *Archetype of Imagination* after *Turn to Frog*, and *Break Open*. 13, transformed (613.7g): also *Poppet Factory* after *Lignify*; in a survey *Gnarled Grovestrider* and *Ulvenwald Behemoth* after *Turn to Frog*. 08, attached (613.7e): in a survey also *Aura Finesse, Crown of the Ages, Ardenn, Intrepid Archaeologist* and *Codsworth, Handy Helper*, and with the *Monster* and *Wicked* Roles. For moved Auras and Equipment the engine already has the right time, so only the rule for Roles reads the old one. 14, world permanents: in a survey also *The Abyss, Serra Aviary, Shifting Woodland* and *Mirrorform*. Right in the survey: counters, control effects, phasing, two copy effects one after the other.
- **05 and 10: the discard of the cleanup step is worked out only after the "until end of turn" and "this turn" effects have ended.** The other direction is wrong too: *Scrounging Skyray* under *Turn to Frog* gets a counter, and the owner of a stolen *Sangromancer* gets its trigger (own). In a survey also about 20 more cards with "whenever you discard", *Cytoshape*, *Magus of the Will*, and a turn that ends by *Time Stop* or *Sundial of the Infinite*.
- **06: the "if" of a trigger is checked after the whole resolution.** Also *Kederekt Parasite* with *Humble Defector*: B draws two cards, then A gets a red permanent, and the Parasite triggers twice (own). In a survey also *Prey Upon*. **A hint for the cause, seen with helper cards only:** events of drawing, damage, milling and dying are compared with the board after the resolution, events of life, tapping and counters at once. 05, 06, 10 and 14 of W95 (*Bonecrusher Giant*) can have the same root.
- **07: one melded or merged permanent counts as two.** *Grave Pact* takes two creatures (own). The card under a mutated creature triggers its own ability twice: *Brindle Shoat* makes two Boars (own). In a survey about 20 more cards, also for sacrifice, exile and return to the hand. It is the wide form of W69 04 and 05. Right in the survey: *Grim Haruspex, Midnight Reaper*, "one or more", "once each turn", and counts of creatures that died.
- **15 and 16, the same kind of permanent.** 15: in a survey also *Soul Partition* and *Hostage Taker*; *Airbending Lesson* gives only one card; *Hurl Through Hell* and *Suspend Aggression* are right. 16: in a survey also *Brisela* and *Chittering Host*, and *Mistcaller*. Effects that make it enter tapped or with counters are right there.
- **01 and 02: a ban on casting looks at the creature card and not at the prepared spell.** *Steel Golem*, which forbids creature spells, refuses the sorcery (own), and *Nevermore* with the name *Peer Review* does not stop it (own). In a survey also *Meddling Mage, Conjurer's Ban, Nullhide Ferox, Permission Denied, Calamity's Wake, Aether Storm* and *Grid Monitor*. Costs, counterspells and permissions read the right card, and so do the same bans for Adventure, Omen and modal double-faced cards.
- **03 and 20: the cost of a card with two parts is worked out from the printed part.** 03: in a survey also *Curse of Silence* and *Council of the Absolute*; it is the wide form of W58 08. 20: *Andradite Leech* does not make a black *Stomp* cost more (own). In a survey also with *Swift End, Wear, Ice, Ribbons* and Omens, with *Mycosynth Lattice*, and with six more cards that change costs. After the cast the colors are right.
- **04:** also *Loxodon Smiter*, and when A has a creature and B has *Hill Giant* and *Dodecapod*, B keeps both (own). In a survey also *Obstinate Baloth, Wilt-Leaf Liege* and *Restore Balance*. The ruling of *Balance* (2016-06-08) says that creatures are counted after the discards. *Smallpox* and *Pox* are right in the survey.
- **11, 17, 18 and 19: two replacement effects, and nobody is asked (616.1).** 11: in a survey also *Kruphix, God of Horizons*. 17: also *Mr. Spock, Science Officer* in a survey. 18: in a survey *Enduring Renewal* comes last beside every other effect that must replace a draw. In the same survey also a stun counter with *Freyalise's Winds* and *Deep Water* with *Pale Moon*. *Obstinate Baloth* beside *Leyline of the Void* or *Rest in Peace* always enters, and its ruling (2022-10-14) says that the player chooses (own). The form of the answer in these files is the one of the other questions of this kind; if the repaired engine asks in another way, change the last line and not the facts.
- **21:** also *Swerve* (own); in a survey *Shunt, Bolt Bend, Misdirection, Imp's Mischief, Ricochet Trap, Meddle, Reroute* and *Torchling*. An empty list is refused rightly. Other questions that must be answered refuse a "no" in the survey.
- **09:** in a survey also with *Nyxborn Wolf, Herald of Torment, Nurturing Licid* and *Cloudform*, and *Autumn-Tail, Kitsune Sage* in the place of the *Crown*. *Aura Finesse* moves the same Aura (own).

## Known faults that are wider

- **W66 01 and 02, the player view stops: *Underworld Breach*.** When *Halvar, God of Battle* or *Combat Thresher* lies in the graveyard and the mana is there, the view stops, and nobody has to cast anything (own). In a survey also *Extus, Oriq Overlord, Esika, God of the Tree, Blex, Vexing Pest* and *Mila, Crafty Companion*. This card is played often, so the fault is more important than it looked.
- **W58 01, convoke that an effect gives:** it is lost for each cast of a prototype or a back face. *Chief Engineer* with the prototype of *Goring Warplow* and with *Sword of the Realms* (own); in a survey also *Inspiring Statuary* and *Eirdu, Carrier of Dawn*, delve from *Teval, the Balanced Scale*, and disturb.
- **W69 13, *Library of Leng*, the player view stops:** in a survey also *Smallpox, Syphon Mind, Strongarm Tactics, Forget, Gerrard's Verdict, Kroxa, Titan of Death's Hunger* and more, and the discard triggers of *Guerrilla Tactics* and *Metrognome*.
- **W76 07, exiled until the source leaves:** only one card of a merged or melded permanent comes back; in a survey also with *Journey to Nowhere, Banisher Priest, Banishing Light, Cast Out* and *Hostage Taker*. **W76 06:** also *Nim Deathmantle, Marchesa, the Black Rose* and *Yedora, Grave Gardener*.
- In surveys: W75 12, a face-down spell and its cost, also with *Conspiracy* or *Arcane Adaptation* and *Goblin Warchief*; W79 10, *Library of Leng* with *Windfall, Wheel of Fortune* and *Dark Deal*; W86 11 and 12, bestow with *Deafening Silence* and *Transcendent Envoy*; W81 06, two *Rooms* and *Echoing Truth*.

## Played, and right

Abilities that look back in time when several permanents leave together (about 340 games), piles, bids and rounds of choices apart from *Balance*, later steps of a spell after a replaced event, one object in two roles, untap limits, extra and skipped turns and steps, and Auras and Equipment that are moved.

## Not decided

- **613.7m, one player's permanents that enter together.** *Open the Vaults* returns *Lignify* and *Illusory Wrappings* to the same creature. The player chooses their order, but nobody is asked, and the creature is always a 0/2 (own). It is rare, so there is no file.
- **Numbers that a player may choose freely end at 62** (*Menacing Ogre, Goblin Game, Wheel of Misfortune*). The engine sets this limit on purpose.
- ***Martial Coup* with X = 5 beside *Chatterfang, Squirrel General*:** the five Squirrels survive. No ruling decides it.
- ***Fumble* on a creature with a bestowed Aura:** who controls the Aura that is a creature again?
