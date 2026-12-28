# Seventy-sixth wave of host B (W76)

28 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B61`. An attack without new cases.

The next 120 cards were attacked ruling by ruling. Then the examples of the Comprehensive Rules were played with real cards, first those of rules 706 to 732: copies, melded and merged permanents, flipped and face-down cards, and prototypes. A survey let cards change zones beside *Grafdigger's Cage*, *Soulless Jailer* and *Worms of the Earth*. Each reported fault was checked again with other scripts and other cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A finds a Forest with Three Visits while Worms of the Earth keeps lands off the battlefield | 614.17, 101.2, 400.7 | **the game stops**: `program_evaluation` | Rampant Growth |
| 02 | Princess Yue would return as a land named Moon, and Worms of the Earth keeps her in the graveyard | 614.17d, 608.2c | **the game stops**: `event_apply` | she returns beside Containment Priest |
| 03 | Twinflame copies Dryad Arbor, and Worms of the Earth lets no land token enter | 614.17d, 111.1, 707.2 | the token enters | Clone as a copy of Dryad Arbor goes to the graveyard |
| 04 | Altered Ego enters as a copy of Clone and then as a copy of Grizzly Bears, without its counters | 707.5, 707.9e | **the game stops**: `invalid_in_flight_choices` | Dack's Duplicate |
| 05 | Student of Elements is flipped, so as a copy of Nezumi Shortfang it is Stabwhisker the Odious | 707.3, 710.2 | it is Nezumi Shortfang, 1/1 | the Student that is not flipped |
| 06 | Chittering Host dies, and A exiles both of its cards with Mimic Vat | 712.21c, 400.7 | one card stays in the graveyard | another creature |
| 07 | Oblivion Ring has exiled Dreamtail Heron over Grizzly Bears, and both cards return when it leaves | 730.3, 730.3c | one card stays in exile | the Bears that are not merged |
| 08 | A names Ribbons for Demonic Consultation and finds Cut // Ribbons | 709.4a, 201.2 | it is not found, and the whole library is exiled | A names Cut |
| 09 | Sigarda, Host of Herons is the only creature, and she is not sacrificed to Pox | 609.3, 101.2 | **the game stops**: `empty_event_transaction` | with a second creature |
| 10 | Vizier of the Menagerie lets A cast Willbender face down from the top of the library | 702.37a, 708.4 | refused: `unknown_ability` | Future Sight |
| 11 | Bandage prevents one damage to B, and B chooses the damage of Banehound, which has lifelink | 615.7, 702.15b | nobody is asked, and the first attacker's damage is prevented | Remedy asks |
| 12 | Plague Boiler has no counter, so A cannot choose to remove one | 608.2d | the choice is accepted, and nothing happens | A puts a counter on it |
| 13 | Herigast gives Shivan Devastator emerge, and the sacrificed Hill Giant pays for X = 3 | 702.119a, 107.3a | refused: `chosen X is not payable for this spell` | Craw Wurm |

**Please take 01, 02, 04 and 09 first,** because the game cannot go on.

## How wide each fault is

**01:** only when a Forest is chosen; when nothing is found, the game goes on. *Rampant Growth, Wood Elves, Crop Rotation, Misty Rainforest, Harrow, Skyshroud Claim* and *Scapeshift* are right beside the Worms.

**02:** also when she was stolen, and with every way to die that was tried. *Grafdigger's Cage* keeps her in the graveyard rightly.

**03: a token that is a copy of a land enters although lands cannot.** Also a token copy of a *Forest*. Cards are right: *Clone* as *Dryad Arbor*, *Phyrexian Metamorph* and *Sculpting Steel* as *Darksteel Citadel*, *Zombify* and *Splendid Reclamation* with land cards, and a land that is exiled and would return at once.

**04:** also *Spark Double* and *Undercover Operative*, that is, the Clones that give a counter. *Dack's Duplicate, Copycrook, Phyrexian Metamorph, Stunt Double* and *Phantasmal Image* are right. When the Ego chooses nothing the second time, it is a 2/2 with its two counters, and that is right.

**05:** also *Akki Lavarunner*, which must be *Tok-Tok, Volcano Born*, and also with *Mirrorweave*. This is the example of rule 707.3. A flipped creature that becomes a copy of *Grizzly Bears* is right.

**06 and 07: an effect that finds "that card" finds only one card of a melded or merged permanent.** 07 is also shown by *Fiend Hunter, Faceless Butcher* and *Touch the Spirit Realm*, for a merged creature and for *Chittering Host*. *Parallax Wave* returns both, and *Cloudshift, Ephemerate* and *Otherworldly Journey* are right as well. 06 is the example of rule 712.21c.

**08:** also *Ribbons* and *Finality*. *Divining Witch*, which has the same text, and 13 other cards that name a card are right.

**09:** also *Tajuru Preserver*. With a creature of another player that can be sacrificed, or with no creature at all, *Pox* is right. *Smallpox, Barter in Blood, Innocent Blood, Death Cloud* and *Wildfire* are right with the same creature.

**10: a permission for creature spells does not cover the face-down spell.** Also *Garruk's Horde* and *Elven Chorus* for the library, and *Muldrotha, the Gravetide* and *Karador, Ghost Chieftain* for the graveyard. A face-down spell is a creature spell (708.4). W64 11 is the same for the command zone.

**11: a prevention shield of a fixed size on one target never asks.** Also *Healing Salve, Swift Maneuver, Femeref Healer, Aven Redeemer* and *Shield of the Ages*, and also for a creature that is blocked by two creatures. The choice matters when a source has lifelink or infect. The file answers the question as it is answered for *Remedy*.

**12:** also *Jinxed Choker*. With one counter and *Solemnity*, "put a counter" is accepted although it is impossible. *Immard, the Stormcleaver* refuses the impossible half rightly. A ruling of the Boiler names it.

**13:** also *Nimbus Swimmer*. With enough mana for the whole cost the sacrifice is refused as well, also for X = 0. Without emerge the spell is right.

## Known faults that were met again

- W69 04 and 05 with a melded creature: *Zulaport Cutthroat, Blood Artist* and *False Demise* trigger two times when *Chittering Host* dies. W70 09 with *Oblation* on the Host.
- *Duplicant* exiles the Host, and nobody is asked which card was exiled last (712.21b).
- W74 10 with *Windshaper Planetar* and three players: *Giant Space Amoeba* still fights a creature of the first player, and *Nemesis of Reason* mills the first player.
- W74 06 with *Stormtide Leviathan*: after *Turn to Frog* no land is an Island any more. With *Humility* it is right.
- W74 16 with *Bonehoard*: the Germ enters as a 0/0, and *Gluttonous Slug* evolves.
- W70 13 with *Odric, Lunarch Marshal*: hexproof from each color is not shared.
- W72 17 with *Licia, Sanguine Tribune* from the command zone.
- W65 20 also when nothing is to be paid: *Mindclaw Shaman* and *Village Rites*. W65 19 with *Yennett, Cryptic Sovereign*.
- W75 05 with *Narset, Parter of Veils*. W69 08 with *Aethersnatch* on a creature spell.
- W73 04 with *Yedora, Grave Gardener*. W62 07 in the random games.

## Checked and right

- Copies of prototyped spells and permanents (718.3c, 718.3d), gifts (702.174c), and creatures without abilities that are Sagas (714.3).
- What happens when a player who leaves the game caused something: *Blood Tyrant, Curse of Vengeance* and *Ramses, Assassin Lord*.
- The bearer of the Ring that is copied, stolen or phased out (701.54).
- Text of the examples for *Unstable Shapeshifter, Quicksilver Gargantuan* and *Tarmogoyf, Vesuvan Doppelganger* and *Clone, Glasspool Mimic, Fork* on *Emerald Charm*, the copy of *Dawnglow Infusion*, *Afflicted Deserter* tokens, *Moonmist*, and *Croaking Counterpart* with *Encouraging Aviator*.
- 2,500 random games in five packs: no new fault, and two stops belong to W62 07.

## Doubtful

- A Clone that enters as a copy of a Clone that copied nothing is not asked a second time.
- *Dance of the Manse* with X = 6 returns *Sol Ring* beside *March of the Machines*: the engine shows a 4/4. The timestamps say 4/4, and a ruling may say 1/1.
- *Colonel Autumn*: a creature with exploit has left the battlefield before its ability resolves. Is it still "a creature you control" that exploits?
