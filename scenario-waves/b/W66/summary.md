# Sixty-sixth wave of host B (W66)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

This wave took the landed games and cast the same card **from the graveyard** instead of from the hand: with a granted flashback, escape or retrace, and with a card that lets a player cast from the graveyard or the library. The end must be the same. The finds were made as small as possible, and each one was checked with the real cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A card with prototype lies in the graveyard while Six gives it retrace, and the game goes on | 702.81a, 702.160a, 718.3 | player view only, stops: `offer.card_source` | the same with Karador |
| 02 | Halvar, God of Battle lies in the graveyard while Six gives it retrace, and the game goes on | 702.81a, 712.11b | player view only, stops: `offer.card_source` | the same with Karador |
| 03 | Petradon escapes and leaves the battlefield: only the two exiled lands return | 607.2a, 702.138a | the three cards that paid for escape return too | cast from the hand |
| 04 | Severance Priest escapes and leaves: only the owner of the exiled card gets a token | 607.2a, 702.138a | a second token for a card that paid | cast from the hand |
| 05 | Clone Shell escapes, exiles Grizzly Bears face down and dies: the Bears enter | 607.2a, 702.138a | `engine fault: program_evaluation` | cast from the hand |
| 06 | Yamabushi's Flame escapes: the creature that it kills is exiled | 608.2c, 614.1a, 702.138a | the creature goes to the graveyard | cast from the hand |
| 07 | Burrog Barrage escapes as the only spell of the turn: no bonus | 608.2c, 702.138a | it counts itself as another spell | cast from the hand |
| 08 | Shadow Slice escapes and is encoded on a creature | 702.99a, 702.138a | player view only, stops: `decision.continuation` | cast from the hand |
| 09 | Tasigur escapes, and delve uses five other cards | 601.2h, 702.66a, 702.138a | `engine fault: zone_change` | cast from the hand |
| 10 | Thrill of Possibility escapes, and a discarded card pays its additional cost | 118.8, 601.2h, 702.138a | player view only, stops: `IncompleteKnowledge` | cast from the hand |
| 11 | Lier gives Chatter of the Squirrel a second flashback cost, and the player pays that one | 601.2b, 702.34a | `cannot_pay` | the printed flashback cost |
| 12 | Think Twice is cast for its flashback cost while Underworld Breach gives it escape | 601.2b, 702.34a, 702.138a | `cannot_pay` | without Underworld Breach |
| 13 | Underworld Breach gives Mogis's Favor a second escape cost, and the player pays that one | 601.2b, 702.138a | `cannot_pay` | the printed escape cost |
| 14 | Six gives Loathsome Chimera retrace, and the player pays its mana cost and discards a land | 601.2b, 702.81a, 702.138a | `cannot_pay` | a card without escape |
| 15 | Lier gives Turn // Burn flashback, and a player pays the mana cost of Burn for Burn | 702.34a, 709.3a, 709.3b | `cannot_pay`, it wants the cost of Turn | cast from the hand |
| 16 | Lier gives Supply // Demand flashback, and a player casts Demand | 702.34a, 709.3a, 709.3b | `engine fault: ability_definition` | cast from the hand |
| 17 | Lier gives Bonecrusher Giant flashback, and a player casts Stomp | 601.3e, 702.34a, 715.3a | refused | cast from the hand |
| 18 | Underworld Breach gives Bonecrusher Giant escape, and a player casts Stomp | 601.3e, 702.138a, 715.3a | refused | cast from the hand |
| 19 | Six gives Ragavan retrace: the player pays its dash cost and discards a land | 118.9, 601.2b, 702.81a, 702.109a | refused | dash from the hand |
| 20 | Hamlet Glutton escapes and is bargained | 118.8a, 601.2h, 702.138a, 702.166a | refused | cast from the hand |
| 21 | Deadly Precision escapes, and its caster sacrifices an artifact rather than paying four | 118.8, 601.2b, 601.2h, 702.138a | `cannot_pay` | cast from the hand |
| 22 | Six gives Goldmeadow Stalwart retrace, and the player pays three and discards a land | 118.8, 601.2b, 601.2h, 702.81a | `cannot_pay` | cast from the hand |
| 23 | Six gives Vitu-Ghazi Inspector retrace, and the player collects evidence and discards a land | 118.8a, 601.2h, 701.59a, 702.81a | refused | cast from the hand |
| 24 | Karador lets a player cast Scathe Zombies from the graveyard, and Rooftop Storm offers a cost of zero | 118.9, 601.2b | refused | cast from the hand |
| 25 | Village Rites escapes, and the creature that was sacrificed for it is exiled for the escape cost | 601.2h, 702.138a | `cannot_pay` | a third card of the graveyard is exiled |
| 26 | Kess lets a player cast Think Twice from the graveyard for its mana cost | 601.2b, 702.34a | `cannot_pay`, it wants the flashback cost | a card without flashback |
| 27 | Karador lets a player cast Loathsome Chimera from the graveyard for its mana cost | 601.2b, 702.138a | `cannot_pay`, it wants the escape cost | a card without escape |
| 28 | Everything Comes to Dust escapes: the Bears stay because a Bear convoked it | 607.2a, 702.51a, 702.51c, 702.138a | the Bears are exiled | cast from the hand |
| 29 | Expropriate escapes and is exiled as its text says | 608.2c, 608.2n, 702.138a | it goes to the graveyard | cast from the hand |
| 30 | Lurrus lets a player cast Sword of the Realms, the back of Halvar, from the graveyard | 601.3e, 712.11b, 712.11c | player view only, stops: `offer.card_source` | cast from the hand |
| 31 | Lurrus lets a player cast Autonomous Assembler prototyped from the graveyard | 601.3e, 702.160a, 718.3a | player view only, stops: `offer.card_source` | cast from the hand |
| 32 | Six gives Halvar retrace, and a player casts Sword of the Realms and discards a land | 601.2h, 702.81a, 712.11b, 712.11c | refused | cast from the hand |
| 33 | Omniscience lets a player cast Goring Warplow prototyped without paying its mana cost | 118.9, 702.160a, 718.3 | refused | the whole card is cast free |

**Please take 1, 2, 30 and 31 first.** The view of a player stops although nobody does anything: the card only has to lie in the graveyard, and the player needs the mana for its second face. After that 3 to 10, 28 and 29: a wrong result or a stop in an ordinary game with *Underworld Breach*. The files 11 to 27, 32 and 33 refuse something that is allowed; the game goes on.

## How wide each fault is

**1, 2, 30, 31, 32: the second face or the prototype of a card in the graveyard.** 965 cards were laid into the graveyard beside twelve cards that let a player use cards there, with mana for everything. *Six* and *Underworld Breach* stop with every prototype card (19 in the test) and with every modal double-faced card whose back is no land (25 or 26): *Blex*, *Bruce Banner*, *Eddie Brock*, *Egon*, *Esika*, *Extus*, *Flamescroll Celebrant*, *Gwen Stacy*, *Halvar*, *Jennifer Walters*, *Kianne*, *King T'Challa*, *Kolvori*, *Magik*, *Mila*, *Miles Morales*, *Monica Rambeau*, *Norman Osborn*, *Pestilent Cauldron*, *Plargg*, *Reidane*, *Rowan*, *Selfless Glyphweaver*, *Tony Stark*, *Torrent Sculptor*, with *Six* also *Augmenter Pugilist*. *Lurrus* stops when only the second face has mana value 2 or less: *Autonomous Assembler*, *Goring Warplow*, *Rootwire Amalgam*, *Egon*, *Halvar*, *Kolvori*. The engine itself permits the cast with *Lurrus* and refuses it with *Six* and *Underworld Breach* (32). Right with *Festival of Embers*, *Karador*, *Kess*, *Lier*, *Niv-Mizzet, Supreme*, *Sedris*, *Varolz*, and from the top of the library with *Future Sight*. The back of a card that is a land can be played from the graveyard and the library.

**3 to 8, 28, 29: the cards that were exiled to pay for escape are taken for the cards that the text speaks of.** The same card from the hand, or with the flashback of *Lier*, is right.

| Text | File | Cards |
|---|---|---|
| "return the exiled cards", "the exiled card" | 3, 4, 5 | *Clone Shell*, *Petradon*, *Pinnacle Starcage*, *Prototype Portal*, *Realm Razer*, *Severance Priest*, *Summoner's Egg*, *The Measure of a Man*, *Worldgorger Dragon* |
| "if a creature dealt damage this way would die, exile it instead" | 6 | *Anger of the Gods*, *Demonfire*, *Incendiary Flow*, *Red Sun's Zenith*, *Serpentine Spike*, *Spikefield Hazard*, *Touch of the Void*, *Underworld Fires*, *Yamabushi's Flame*, *Yamabushi's Storm* |
| "another spell" | 7 | *Burrog Barrage*, *Soul Reap* |
| cipher | 8 | *Hands of Binding*, *Last Thoughts*, *Mental Vapors*, *Midnight Recovery*, *Paranoid Delusions*, *Shadow Slice*, *Voidwalk*, *Whispering Madness* |
| "a creature that convoked this spell" | 28 | *Everything Comes to Dust* |
| "Exile Expropriate" after a vote | 29 | *Expropriate*; nine other spells that exile themselves are right |

**9: delve and escape.** The automatic payment takes the cards for escape a second time. *Ethereal Forager*, *Rite of Undoing*, *Sibsig Muckdraggers*, *Soulflayer*, *Tasigur's Cruelty*, *Tasigur, the Golden Fang*, *Temporal Trespass*, *Will of the Naga*. With the full price in mana it is right.

**10: a card from the hand, or a permanent, pays an additional cost beside escape or retrace.** *Abandon Hope*, *Collective Brutality*, *Demonic Collusion*, *Devastating Dreams*, *Firestorm*, *Honor the God-Pharaoh*, *Restless Dreams*, *Seize the Spoils*, *Sickening Dreams*, *Sonic Seizure*, *Thrill of Possibility*, *Tormenting Voice*, *Turbulent Dreams*, *Waste Away*; with *Six* the three cards *Delraich*, *Demon of Death's Gate* and *Guardian of the Great Door*.

**11 to 14, 26, 27: a card with its own cost for the graveyard hides every other way to cast it from there.** A card with a printed flashback or escape can only be cast for that cost, whatever *Festival of Embers*, *Karador*, *Kess*, *Lier*, *Six* or *Underworld Breach* permit; and *Underworld Breach* hides a printed flashback. The rulings of *Lier* and *Snapcaster Mage* say that a player may choose any of the flashback costs, the ruling of *Kess* speaks of flashback as "another permission", and *Karador* says that the player announces which permission is used.

**15 and 16: the second half of a split card costs what the first half costs.** With every granted flashback, escape or harmonize: *Lier*, *Past in Flames*, *Snapcaster Mage*, *Songcrafter Mage*, *Underworld Breach*. *Cease // Desist*, *Connive // Concoct*, *Cramped Vents*, *Dollmaker's Shop*, *Fire // Ice*, *Incubation // Incongruity*, *Turn // Burn*. When the first half has {X} the engine stops (16). A cheaper second half is overpaid, a dearer one is too cheap.

**17 and 18: an Adventure from the graveyard.** The rulings of *Lier* (2 October 2025) and *Underworld Breach* (24 January 2020) name this case. All Adventure cards of the test are refused; the creature itself is right.

**19: another cost beside retrace.** Bestow, dash, emerge and evoke are refused with *Six* (30 cards), and right with *Karador* and *Kess*. Kicker and mutate are right.

**20 to 23: an additional cost with a choice beside escape or retrace.** Bargain (all 14 cards of the test with *Underworld Breach*), "sacrifice, discard, reveal or pay" (*Bayou Groff*, *Bitter Triumph*, *Caustic Exhale*, *Deadly Precision*; with *Six* *Dusk Mangler*, *Goldmeadow Stalwart*, *Morkrut Behemoth*, *Souls of the Lost*, *Squeaking Pie Sneak*, *Wren's Run Vanquisher*), collect evidence. With *Lier* all three are right.

**24: a cost that another permanent offers.** *Fires of Invention*, *Fist of Suns*, *Jodah, Archmage Eternal*, *Leyline of Mutation* and *Rooftop Storm* work from the hand, from exile and from the top of the library, but not from the graveyard with *Karador*, *Kess* or *Six*.

**25:** the ruling of *Underworld Breach* (24 January 2020) says that a card that was put into the graveyard for another cost of the same spell may be exiled for escape. The scenario language may have no way to say in which order the costs are paid.

**33:** the ruling of the prototype cards (14 October 2022) says that a card that is cast without paying its mana cost can be cast prototyped.

## What shows nothing new

- **Casts from the graveyard and the library:** about 20,000 landed games were played again with the card in the graveyard (*Karador*, *Kess*, *Lier*, *Six*, *Underworld Breach*, or a granted keyword) or on top of the library (*Future Sight*). Escalate, kicker, buyback, overload, mutate, evoke, emerge and dash are right with *Karador*, *Kess* and *Future Sight*.
- **A third player, and the roles of two players exchanged:** about 12,000 landed games. The 94 differences are cards that speak of every player, or a random opponent.
- **Single rules without a case until now:** double strike or first strike given or lost after the first damage (702.4d, 702.7c), a band that an effect declares blocked (702.22i), a creature exerted twice (701.43b), a manifested instant card turned up (701.40g), exchanged zones when one is empty (701.12f), backup when the source loses its abilities or dies (702.165d), cycling and unearth twice on one card, replicate with split cards.
