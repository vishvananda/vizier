# Eighty-ninth wave of host B (W89)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Eight surveys without new cases, each on mechanics that no survey had aimed at.

The surveys played: mechanics that mark a creature or a turn; named tokens and groups that a card counts; copies of cards that are cast; famous combinations and older mechanics; the rules of Commander; keyword mechanics in two halves; and costs that are paid while something resolves. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Coalition Warbrute attacks past Propaganda, and A enlists Grizzly Bears | 702.154a, 508.1g, 508.1h | **stops**: `invalid_in_flight_choices` | no tax |
| 02 | Glorybringer attacks past Propaganda, and A exerts it to deal 4 damage to Hill Giant | 701.43a, 508.1g, 508.1h | **the exert is lost without a message** | no tax |
| 03 | Eastfarthing Farmer creates two Food tokens with Anointed Procession, and Grizzly Bears gets +2/+2 twice | 603.12a, 614.1a | one trigger | Curse of the Werefox |
| 04 | Auron, Venerated Guardian gets two counters with Hardened Scales, and A exiles two creatures | 603.12a, 614.1a | one trigger | no Hardened Scales |
| 05 | Benalish Hero attacks in a band with Isamaru beside Cathedral of Serra | 702.22c | refused: `illegal_attacker` | no Cathedral |
| 06 | Grizzly Bears blocks Benalish Hero and with it the whole band with Boggart Brute | 702.22h, 702.111b | refused: `illegal_blocker` | Air Elemental in the band |
| 07 | Doubling Season does not double the counters that pay the cumulative upkeep of Aboroth | 702.24a, 614.16, 118.12 | four counters and not two | no Doubling Season |
| 08 | A copy of Decorum Dissertation resolves, the card is countered, and paradigm works in the next first main phase | 702.192a, 707.10 | nothing is offered | the card resolves |
| 09 | A casts the commander Brinelin, the Moon Kraken from the command zone for the cost of Fist of Suns | 118.9, 903.8 | refused: the cost is not offered | from the hand |
| 10 | A discards for the cumulative upkeep of Vexing Sphinx beside Library of Leng, and the card goes to the graveyard | 702.24a, 118.12, 614.1a | the Library asks, and the card may go on top | Tormenting Voice |
| 11 | B gets one Survivor token for the cumulative upkeep of Varchild's War-Riders beside Parallel Lives of B | 702.24a, 614.16, 118.12 | two tokens | Primal Vigor (two tokens are right) |
| 12 | Two creatures connive for Change of Plans, and A lets Grizzly Bears connive first | 701.50c | nobody is asked | one creature |
| 13 | Each player draws for Temple Bell, and A does not reveal Terminus | 702.94a, 121.2 | player view of A only, **stops**: `IncompleteKnowledge` | Divination |

**Please take 02 and 01 first, then 09, 13, 03 and 04, then 10.** 02 is a wrong result without a message in a common game, and 09 is about commanders.

## A question and a payment in the same declaration: 01 and 02

As a player declares attackers, the game first asks the question of the creature and then the attack tax. The answer does not survive the payment.

- **02:** the creature is not exerted at all. No "when you do", no "whenever you exert a creature", and it untaps in the next untap step. Also *Glory-Bound Initiate, Watchful Naga, Hooded Brawler, Emberhorn Minotaur, Trueheart Twins*; with *Ghostly Prison, Archangel of Tithes* and *Brainwash*. The automatic payment of the player view stops as well (`InvalidObservation`), so only a payment by hand shows the lost exert there. Right: a tax for attacking another player, an attacked planeswalker beside *Propaganda*, and other attack triggers beside a tax (battle cry, exalted, training, *Hellrider, Audacious Thief*).
- **01:** also when A declines, with a payment by hand and with *Ghostly Prison*. In a survey also *Balduvian Berserker, Argivian Cavalier* and five more attackers, *Windborn Muse, Sphere of Safety, Baird, Elephant Grass* and *Brainwash*.

## A cost is not an effect: 07, 10 and 11

"You may [do something]. If you do" and cumulative upkeep are costs that are paid as the ability resolves (118.12). Cards that say "if an effect would" or "if an effect causes" do not touch them.

- **07:** also *Dream Seizer* (blight); in a survey *Sourbread Auntie*. The age counter is doubled, and that is right. Right: a cost of an activation (*Devoted Druid*).
- **10:** also *Keldon Raider* and *Bitter Reunion*. The rulings of the Library say "costs aren't effects". Right: a cost of casting; in a survey echo, *Masticore* and *Solitary Confinement*.
- **11:** also *Doubling Season*; in a survey *Anointed Procession*. *Primal Vigor* says "if one or more tokens would be created" and applies to costs too. A repair must keep this difference.

## An event that is doubled: 03 and 04

Three rulings of 2024-06-07 on cards with the same words say "once for each" (*Ajani, Nacatl Avenger; Etched Slith*; and *Craig Boone* "once for every two").

- **03:** also with *Doubling Season*, and *Faebloom Trick* (four tokens, one trigger). Right: *Curse of the Werefox* triggers twice.
- **04:** also with *Doubling Season*.
- The order question of the two triggers is written as *Curse of the Werefox* asks it now. If the repair asks it for another object, please change that line.
- Right with a token doubler: 22 cards that create a token copy (*Kiki-Jiki, Feldon, Saheeli Rai, Molten Echoes, Flameshadow Conjuring, Heat Shimmer* and others). **Not right: *Splinter Twin* stops the game with each doubler** (`effect_identity`). That is the wide form of W79 03, *Mirage Phalanx*.

## The other faults

- **05:** in a survey also *Adventurers' Guildhouse* and *Master of the Hunt*, and *Timber Wolves, Mesa Pegasus* and *War Elephant* as the creature with banding.
- **06:** the rulings say "the band can be blocked by any creature that could block a single creature in the band". In a survey also menace from *Goblin War Drums*, and *Charging Rhino* when two creatures block. Right: a band with a creature that flies (own); in a survey landwalk, unblockable and about 15 more.
- **08:** in a survey also *Germination Practicum* with *Reverberate*, and an opponent who copies the spell and gets nothing. The comment in `paradigm.rs` says that a copy does not count; the rule has no such condition.
- **09:** the wide form of W73 05 and W66 24 (*Rooftop Storm*). Also *Jodah, Archmage Eternal, Fires of Invention* and *As Foretold* in the command zone, and *Fist of Suns* and *Jodah* for a card in the graveyard with *Karador*; in a survey *Conspiracy Unraveler*, and *Muldrotha* in place of *Karador*. Right: the hand; in a survey the top of the library and exile.
- **13:** also *Vision Skeins*, with the card revealed or not; in a survey *Secret Rendezvous, Prosperity*, three players, and *Words of Wisdom* when the second player holds the card.

## What is right

All of this is from surveys, unless we say "own".

- **Marks:** saddle, exhaust, speed, boast, backup, stun, shield and finality counters, renown, monstrosity, adapt, evolve, training, mentor, exalted, toxic, decayed, suspect, goad with two players, the Ring.
- **Tokens with a name:** Role, Powerstone, Treasure, Food, Clue, Blood, Map, Junk, Lander, Incubator, beside doublers and *Academy Manufactor*. **Groups:** party, outlaws, domain, delirium, threshold, metalcraft, devotion, coven, historic, modified, celebration, descend.
- **Copies that are cast:** *Isochron Scepter, Elite Arcanist, Arcane Bombardment, Mnemonic Deluge*, both *Narsets*, *Jeleva, Shiko*, cipher, rebound without an additional cost.
- **Combinations:** *Dark Depths* with *Thespian's Stage* and *Vampire Hexmage, Scapeshift* with *Valakut, Laboratory Maniac, Thassa's Oracle, Necropotence, Kiki-Jiki, Painter's Servant, Helm of Obedience, Heliod* with *Walking Ballista, Mikaeus* with *Triskelion, Worldgorger Dragon, Mycosynth Lattice* with *Karn*.
- **Commander:** the tax with other costs, commander damage after a copy, theft and a face-down turn, the way to the command zone from each zone, color identity, Lieutenant, eminence, experience counters.
- **Keywords:** ward with odd costs, ninjutsu, echo, graft, split second, gravestorm, amass, proliferate, endure, offspring, gift, the four bendings, Omen, harmonize, mayhem, station, embalm, impending, read ahead.
- **Own:** a card that an opponent makes a player discard as a choice (*Torment of Hailfire* with *Loxodon Smiter, Dodecapod, Obstinate Baloth, Guerrilla Tactics, Metrognome, Spiritual Focus*).

**The sweep** of every second landed permanent through a short turn goes on: 8,000 of 10,957 cards with a removal in response, 7,620 of them to the end, nothing new.

## Known faults with new cards

- W53 03: "For Mirrodin!" and living weapon beside *Panharmonicon* (*Goldwarden's Helm, Sylvok Battle-Chair, Flayer Husk*; survey).
- W69 17: rebound of a card with a mandatory additional cost can never be cast (*Village Rites*, own; *Altar's Reap, Tormenting Voice*, survey).
- W67 01 and 02: also after airbend (*Esika* as *The Prismatic Bridge, Phyrexian Fleshgorger* with prototype; survey).
- W77 02: a finality counter, *Rest in Peace* or *Leyline of the Void* beside *Darksteel Colossus* and *Progenitus* (survey). W65 02: *Brokkos* (survey).
- W53 06: *Tresserhorn's Lord, Returned*. W78 04: *Windrider Wizard*. W84 15: *Aboroth* beside *Melira*. W55 03 and W53 05: amplify (*Ghastly Remains, Daru Stinger, Kilnmouth Dragon*). W69 13: *Gerrard's Verdict, Seasoned Pyromancer, Mind Maggots* beside *Library of Leng* (all surveys).

## Not decided

- Two sources that give the same spell replicate (two *Djinn Illuminatus*): one instance is offered. The number of copies is the same; only a counterspell for one trigger shows it.

## Not played

Outlast, awaken, surge, meld, manifest dread, cloak, casualty, alliance, blitz, bargain, craft, plot, freerunning, survival, mobilize, warp, web-slinging, spectacle; transmute, clash, conspire, level up, umbra armor, soulbond, extort, bloodrush, scavenge, unleash, tribute, exploit, provoke, rampage, modular, ripple, fortify.
