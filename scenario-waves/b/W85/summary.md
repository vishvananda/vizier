# Eighty-fifth wave of host B (W85)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Eleven more surveys without new cases, two sweeps over all landed cards of a kind, and the last runs over all landed cases.

The surveys played: payments that the game makes by itself (three times: plain spells, during a resolution, everywhere else), mana sources with side effects, forced and forbidden attacks and blocks, effects whose source has gone, face-down cards, permanents that carry a state (Vehicles, Spacecraft, Rooms, Classes, Cases, levels, day and night), triggers that trigger an additional time with extra combats and phases, whole turns of twelve popular decks, and whole turns with the newest sets. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | B protects Invasion of Zendikar and controls Blazing Archon, and Grizzly Bears attack the battle | 508.1c, 310.5 | refused: `illegal_attacker` | no Archon |
| 02 | Craw Wurm attacks past Propaganda beside Ashnod's Altar, and two Mountains pay | 508.1h, 508.1i | player view only, **stops**: `RulesFault(Characteristics)` | no Altar |
| 03 | A pays for extort with Caves of Koilos, takes one damage and gains one life | 702.101a, 118.12 | **the game stops**: `event_apply` | a Swamp |
| 04 | An Island and Cascade Bluffs pay for Shock by themselves | 605.3a, 601.2g | refused: `cannot_pay` | Boros Signet |
| 05 | A Mountain pays for Shock beside Citanul Hierophants, Grizzly Bears and Ashnod's Altar | 605.3a, 601.2h | player view only, **stops**: `RulesFault(ManaAbilityShape)` | no Altar |
| 06 | Revered Elder dies in response to its own prevention ability | 113.7a, 608.2b | **the game stops**: `characteristics` | the Elder is still there |
| 07 | Grizzly Bears attack and are sacrificed to pay their own attack tax, and nothing attacks | 508.1i, 508.1k | **the game stops**: `characteristics` | another creature is sacrificed |
| 08 | A sacrifices Grizzly Bears to Ashnod's Altar while paying for the ability of Millstone | 602.2b, 605.3a | refused: `cannot_pay` | the Altar used before the ability |
| 09 | A manifested Hystrodon is turned face up for its mana cost | 701.40c, 701.40b | refused: `unknown_ability` | turned up for its morph cost |
| 10 | Illusionary Mask with X = 0 casts Walking Ballista face down | 107.3g, 708.4 | the Ballista is not offered | Ornithopter |
| 11 | Illusionary Mask with X = 0 cannot cast Dryad Arbor, which has no mana cost | 118.6, 202.1b | it is offered | Grizzly Bears |
| 12 | Six Forests pay for Craw Wurm, and Grizzly Bears are not sacrificed to Ashnod's Altar | 118.3c, 601.2g | player view only: the Bears are sacrificed | Giant Spider with four Forests |
| 13 | Six Forests pay for Craw Wurm, and Crystal Vein is not sacrificed | 118.3c, 601.2g | it is sacrificed | Grizzly Bears as the spell |
| 14 | A Room with both doors unlocked has the mana value 6 and is no target for Abrupt Decay | 709.4b, 202.3d | it is destroyed | one door unlocked |
| 15 | A Room with both doors locked has the mana value 0, and Ratchet Bomb destroys it | 709.5, 709.5d | it stays | Leyline of the Void and four counters |
| 16 | Wurmwall Sweeper is stationed, becomes the target of Ovinize and is a 0/1 creature | 613.6, 613.1d | it is no creature any more | Dress Down |
| 17 | The game is saved while the second mode of Disciple of Perdition asks for its target | 603.3c, 700.2b | **the game cannot be loaded**: `checkpoint.in_flight` | only the second mode is chosen |
| 18 | A Forest was tapped for mana, and Cavern of Souls pays the rest of Grizzly Bears | 601.2g, 106.6 | refused: `cannot_pay` | Unclaimed Territory |
| 19 | Two untapped Forests beside Cavern of Souls pay for Grizzly Bears | 601.2g, 106.6 | native only, refused: `cannot_pay` | Unclaimed Territory |

**Please take 19 and 18 first, then 03, 12, 13, 05 and 02.** All seven are ordinary games in which the game pays by itself: *Cavern of Souls*, a pain land beside extort, a creature or a land that is given up without need, and *Ashnod's Altar* on the battlefield. Then 14 and 06.

## The older lists "checked and right" stand

W84 said that an artifact on the battlefield hides some faults of the player view, and that our survey games had two helper artifacts. All survey scripts of W79 to W84 were played again without them (1,785 scripts, of W79 the first four folders), and no stop had been hidden. The run finds W84 18 when it is put among them, so it would have seen others.

## How wide each fault is

**01:** also *Reverence* and *Form of the Dragon*. A survey found the same for *Teferi's Moat*, the Vows, *Spectral Grasp, Eriette of the Charmed Apple, Storm Windrider, Sandwurm Convergence, Queen Mother Ramonda* and *Elephant Grass*. "Can't attack you" does not speak of a battle that this player protects. "Can't attack you or planeswalkers you control", taxes, and attacks on planeswalkers are right.

**02:** *Propaganda* and *Ghostly Prison* with *Ashnod's Altar, Phyrexian Altar*, or *Skirk Prospector* and an attacking Goblin (survey: *Phyrexian Tower, Krark-Clan Ironworks* with an attacking artifact creature, *Windborn Muse, Sphere of Safety*, three players). Right: *Blood Pet*, *Skirk Prospector* with another attacker, the tax paid by hand.

**03:** the mana ability deals damage to the player while a resolution asks for mana, and the same resolution then gains life for this player. Also *Basilica Guards*, and *Lifesmith* with *Ancient Tomb*, by hand too. A survey found the same for *Ivory Cup, Wooden Sphere, Soul Net, Syndicate Enforcer* and *Faith of the Devoted*, and for the other pain lands, two Talismans and *Tarnished Citadel*. Right: *City of Brass* and *Horizon Canopy*, the land tapped before the payment, the payment declined, and *Myrsmith*, which gains no life.

**04:** a survey found the same for *Fetid Heath, Graven Cairns, Mystic Gate, Flooded Grove, Twilight Mire, Sunken Ruins, Fire-Lit Thicket* and *Rugged Prairie*. With the filter land tapped by hand first it is right.

**05:** the permanent that grants a mana ability could itself be sacrificed for mana. *Enduring Vitality, Joiner Adept, Manaweft Sliver, Sachi, Battery Bearer, Thranduil the Strategist* and *Marvin, Murderous Mimic* beside *Ashnod's Altar*; *Citanul Hierophants* also with *Phyrexian Altar* and *Phyrexian Tower*; *Chromatic Lantern* beside *Krark-Clan Ironworks*. Right: *Cryptolith Rite, Elven Chorus* and *Tyvar Kell*, which an altar cannot take, and *Skirk Prospector* and *Blood Pet* beside the Hierophants.

**06:** also *Ordruun Commando, Ethereal Champion, Opal-Eye, Konda's Yojimbo* and *Rock Hydra*, with *Murder, Boomerang* and *Disfigure* (survey: *Ursine Fylgja*, and a flicker). "Prevent the next N damage that would be dealt to this creature" cannot be made for a creature that has gone. "Prevent all damage" is right.

**07:** also *Ghostly Prison* with *Phyrexian Tower*, and with a second attacker. A survey found the same for *Skirk Prospector, Krark-Clan Ironworks* and *Generator Servant*. A blocker that pays its own block tax in this way is right (survey).

**08:** also *Revered Elder* with a Plains beside it. A survey found the refusal for a payment during a resolution (*Lunar Mystic, Mana Leak*), for cumulative upkeep and for turning a card face up, with five such sources. A spell and an attack or block tax can be paid with them.

**09:** the engine offers only the morph or disguise cost. *Zombie Cutthroat* pays 5 life although five mana are there. A survey found the same for *Gathan Raiders*, for cards with disguise, and through *Soul Summons* and *Ransom Note*. A manifested creature without morph is turned up with "ability printed 1", so the file uses this number for the mana cost.

**10:** also with X = 4. A survey found the same for *Hooded Hydra, Endless One* and *Hangarback Walker*. **11:** also with X = 1; *Asmoranomardicadaistinaculdacar* too (survey).

**12 and 13: the automatic payment gives things up although the lands are enough.** No rule says how the game chooses when a player lets it pay. But the player loses a permanent, and smaller spells show that this is not wanted.
- We cast *Craw Wurm* with eight untapped Forests beside each landed card that speaks of mana (2,408 cards), and *Grizzly Bears* with three.
- **Both boundaries** give up 11 lands (*Ancient Spring, Crystal Vein, Dwarven Ruins, Ebon Stronghold, Geothermal Crevice, Havenwood Battleground, Irrigation Ditch, Ruins of Trokair, Sulfur Vent, Svyelunite Temple, Tinder Farm*), 15 creatures (*Basal Sliver, Basal Thrull, Blood Vassal, Catalyst Elemental, Composite Golem, Generator Servant, Morgue Toad, Reckless Barbarian, Tinder Wall, Verdant Eidolon* and the five Attendants), and *Black Lotus, Lotus Bloom* and *Gaea's Touch*. Native begins at four mana (*Giant Spider* with four Forests and *Crystal Vein*), and for *Black Lotus* and six others at two.
- **Only the player view** sacrifices the Bears to *Ashnod's Altar, Phyrexian Altar, Phyrexian Tower* and *Illuminor Szeras*, gives up *Krark-Clan Ironworks* and *Soldevi Adnate*, and pays life or takes damage with *Ancient Tomb, Boseiju, Who Shelters All, Hall of the Bandit Lord* and *Eumidian Hatchery*. It begins at six mana, at five with eight lands. *Durkwood Boars* with five Forests are right.
- *Blood Pet, Lotus Petal*, a Treasure, *Mana Confluence, City of Brass, Horizon Canopy, Gemstone Mine* and *Elvish Spirit Guide* are left alone. So the sources with two or more mana for one activation seem to be preferred, and the player view seems to take the first payment that it has when its search is cut off.
- When the lands are not enough, the player view sacrifices a creature of its own choice (*Krenko, Mob Boss* although a Treasure is there), and native refuses. Which of the two is wanted?

**14 and 15:** the engine reads the mana value of the door that was cast, or of the left one. *Ratchet Bomb* shows it too. A survey found the same for *Pernicious Deed* and *Opalescence*, and for *Glassworks* and *Unholy Annex*. The ruling of 2024-09-20 says that a Room with both doors unlocked has the sum. One unlocked door is right. A *Mirrorweave* that makes other creatures into copies of a Room should make them nameless 0/0 creatures; they stay 5/5 (survey, one script).

**16:** also *Turn to Frog*. A survey found the same with *Snakeform, Humble, Polymorphist's Jest* and *Warkite Marauder*, and for *Lumen-Class Frigate, Uthros Scanship, Weatherlight Compleated* and a solved *Case of the Gorgon's Kiss*. *Wrath of God* then misses the Sweeper. *Dress Down* is right, *Humility* too (survey). It is the family of W74 06 and W75 11: an effect begins in layer 4 and goes on although its ability is lost in layer 6.

**17:** also *Bumi, King of Three Trials* with the modes 1 and 3, and *Caesar, Legion's Emperor*. A chosen mode without a target stands before one that asks for its target. *Titan of Industry* with [1, 3] and [2, 3] is right.

**18:** also with the green mana in the pool from another source, and *Delighted Halfling* with *Thrun, the Last Troll*. With the ability "Add {C}" of the Cavern used first it is right.

**19 widens W57 08** (*Jade Orb of Dragonkind*). Also one Forest and the Cavern, three Mountains and *Hill Giant*, and *Delighted Halfling* with a legendary spell. In the sweep also *Animal Attendant, Biophagus, Generator Servant, Gilanra, Caller of Wirewood, Lapis Orb of Dragonkind, Pyromancer's Goggles* and *Scaled Nurturer*. Perhaps native refuses when two payments differ in whether the mana with the rider is spent. Right: *Unclaimed Territory, Secluded Courtyard, Opal Palace, Boseiju*, and the Cavern with another type named.

## Runs over all landed cases

- **A answers its own spell or ability** (bounce, phasing, a change of control, *Turn to Frog*, a flicker, *Murder*): all five packs are complete, about 167,000 games. Nothing new after W84.
- **One question is answered in another way**: the other half of pack 62 and half of 60, 61 and 63, about 68,000 games. Nothing new.
- **A mana source that sacrifices something, or a similar permanent, is added** to a third of the cases: pack 61 is complete (33,112 games), pack 60 in part. 15 games stop in the player view, and all belong to 02, 05 and 12: also *Jaheira, Friend of the Forest, Hazel's Brewmaster, Nexos, Koskun Falls, Goblin Spymaster* and *Dáin, Lord of the Iron Hills*. The run goes on.
- **A save after each action**: all five packs, 95,518 cases, 208 of them fail. Here is the whole list.

| Message | Cards |
|---|---|
| `invalid_in_flight: checkpoint.play_instruction` (60 cards: a card that is cast by miracle, cascade, rebound, suspend, cipher or an effect asks for its target; W82 17) | *Ancestral Vision; Arc Blade; Arcane Heist; Artful Maneuver; Banishing Stroke; Blessed Reincarnation; Blessings of Nature; Bonfire of the Damned; Center Soul; Chimil, the Inner Sun; Consuming Vapors; Curse of the Cabal; Decorum Dissertation; Demonic Dread; Distortion Strike; Echocasting Symposium; Emerge Unscathed; Entreat the Angels; Entreat the Dead; Ephemerate; Fantastic Elasticity; Flame On!; Gandalf of the Secret Fire; Hands of Binding; Inevitable Betrayal; Invisible Force Field; It's Clobberin' Time!; Mental Vapors; Midnight Recovery; Mindstab; Monstrous Vortex; Ojutai's Breath; Paranoid Delusions; Petrified Plating; Phthisis; Plunder; Prey's Vengeance; Profound Journey; Quandrix, the Proof; Quantum Misalignment; Quintorius Kand; Reality Strobe; Recurring Insight; Restoration Seminar; Revenge of the Hunted; Rift Bolt; Rousing Refrain; Shadow Slice; Shivan Meteor; Staggershock; Stolen Identity; Taigam's Strike; Thunderous Wrath; Vanishment; Virulent Swipe; Void Squall; Voidwalk; Wild-Magic Sorcerer; Writ of Return; Yidris, Maelstrom Wielder* |
| `in_flight_outcome_mismatch: checkpoint.idempotency` (38 cards: a trigger asks for its mode or target after a cast or a land drop; W81 11, W82 04) | *Balduvian Shaman; Bejeweled Warg; Cosmogrand Zenith; Criminal Past; Depth Defiler; Djinn of the Fountain; Dread Presence; Elven Raft-Steerer; Falthis, Shadowcat Familiar; Federation Outpost; Felidar Retreat; Gollum, Riddle Master; Hullbreaker Horror; Jeska, Thrice Reborn; Judith, Carnage Connoisseur; Kykar, Zephyr Awakener; Monument to Endurance; Ni'Var Science Academy; Ojutai Exemplars; Q Continuum; Quark's Bar; Radagast, Wizard of Wilds; Redemptor Dreadnought; Relic Bind; Retreat to Coralhelm; Retreat to Emeria; Retreat to Hagra; Retreat to Kazandu; Retreat to Valakut; Silverback Elder; Summon: Magus Sisters; Tectonic Giant; The Fantastic Four; The Unicomplex; The Vision; Tiller Engine; Umaro, Raging Yeti; Vision, Synthezoid Avenger* |
| `invalid_in_flight: checkpoint.in_flight` (3 cards: file 17) | *Bumi, King of Three Trials; Caesar, Legion's Emperor; Disciple of Perdition* |

## Known faults that were met again

- W57 03 (foretelling takes no lands by itself): suspend and plot too (*Rift Bolt, Search for Tomorrow, Slickshot Show-Off*; survey).
- W57 06 (a manifested card is not turned up with lands): also *Hill Giant* with six Mountains (survey).
- W76 10 (a face-down cast from the top of the library): also from the graveyard with *Muldrotha, the Gravetide* (checked), *Karador, Ghost Chieftain* and *Chainer* (survey).
- W77 10 (an added upkeep is not the "next upkeep"): also with *Sphinx of the Second Sun*, and for rebound (*Ephemerate*).
- W79 05 (two cards exiled by one ability that is triggered two times): also *Clone Shell* with *Panharmonicon*.
- W83 10 (a delayed exile acts on a phased-out permanent): also *Knight Luminary*, cast for its warp cost and phased out with *Slip Out the Back*.
- W34 02 and W35 06: the Adventure half of an airbent card cannot be cast from exile (*Bonecrusher Giant*; survey).

## Checked and right

- **Whole turns of twelve popular decks** (sacrifice, tokens, landfall, spells, graveyard, blink, Equipment, counters, artifacts, taxes, Elves, three players) with ten to fifteen permanents and automatic payments: every judged result is right (survey).
- **The mechanics of the newest sets**, on boards of six to ten permanents and crossed with fifteen common old cards: no new fault (survey). Few of these games had two full turns.
- **Triggers that trigger an additional time or not at all**, linked exile with them, extra combats, extra phases: only two known faults.
- **Upkeep costs, payments of other players, special ways to cast, abilities from other zones, special actions**, paid with lands: right, apart from the files above.
- **Face-down cards** in combat, stolen, copied, killed, saved, with ward, exiled face down, with three players: right, apart from 09 to 11.
- **Effects whose source has gone**: about 60 emblems, "when you next cast", impulse draws, about 400 abilities of creatures that died in response: only 06.
- **States**: crew, saddle, station, Classes, Cases, levels, flip cards, soulbond, renown, monstrosity, exhaust, day and night, prototype.

## Not a fault, but slow

A spell with flashback that another card grants takes the player view 2.5 seconds of CPU time beside five Mountains and eight *Lotus Petals* (*Past in Flames* and *Shock*). Native takes 0.04 seconds, and the same board with a *Shock* from the hand 0.5 seconds. With *Thousand-Year Storm* and five creatures with triggers a survey measured nine seconds.
