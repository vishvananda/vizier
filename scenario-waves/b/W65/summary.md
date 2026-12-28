# Sixty-fifth wave of host B (W65)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

This wave finished the Commander rules (tax, partners, color identity, damage, copies, merged and melded commanders) and then took the rules that no case names yet. The largest find is among those: **spells that change a word in a text (612)**. The finds were made as small as possible.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Shorikai, a legendary Vehicle, can be a commander | 903.3 | `can_be_commander` is false | a legendary creature |
| 02 | Unsummon returns a commander on which Dreamtail Heron has mutated; its owner puts the commander into the command zone | 903.9b, 903.9c, 903.3c | nobody is asked | Murder on the same creature (903.9a) |
| 03 | Magical Hack on Urborg, Tomb of Yawgmoth: Swamp becomes Forest, and an Island is a Forest too | 612.1, 612.2 | the Island is still a Swamp | an unrelated word is changed |
| 04 | Magical Hack on Skyshroud Claim on the stack: it finds a Swamp | 612.1, 612.2 | it finds nothing | a Forest without the change |
| 05 | Sleight of Mind on Thatcher Revolt on the stack: the tokens are green | 612.1, 612.2 | they are red | Battle Screech |
| 06 | Glamerdye on Keeper of Kookus: its ability gives protection from black | 612.1, 612.2, 702.16b | Murder may target it | Murder without the change |
| 07 | Sleight of Mind on Genju of the Falls: the Island becomes red | 612.1, 612.2 | it becomes blue | without the change |
| 08 | Sleight of Mind on Nim Deathmantle: the equipped creature is red | 612.1, 612.2 | it is black | without the change |
| 09 | Sleight of Mind on Sapseep Forest: two red permanents allow the ability | 612.1, 612.2, 602.5b | refused | two green ones without the change |
| 10 | Sleight of Mind on Omnath, Locus of Mana: it counts red mana | 612.1, 612.2 | it counts green mana | an unrelated word is changed |
| 11 | Sleight of Mind on Amphibious Kavu: a red blocker makes it larger | 612.1, 612.2 | it does not trigger | a blue blocker without the change |
| 12 | Glamerdye on Martyr of Sands: a red card is revealed for the cost | 612.1, 612.2 | refused | a white card without the change |
| 13 | Sleight of Mind on Heliod, God of the Sun: devotion to green makes it a creature | 612.1, 612.2, 700.5 | it is no creature | an unrelated word is changed |
| 14 | Magical Hack on Deadfall: a creature with forestwalk cannot be blocked again | 612.1, 612.2, 702.14c | it may be blocked | an unrelated word is changed |
| 15 | Glamerdye on Mountain Titan: a red spell puts a counter on it | 612.1, 612.2, 603.7 | no counter | a black spell without the change |
| 16 | Magical Hack on Magus of the Coffers: two Islands give two black mana | 612.1, 612.2 | no mana | two Swamps without the change |
| 17 | Alter Reality on Fylamarid: a white creature cannot block it | 612.1, 612.2, 509.1b | the block is accepted | the same block without the change |
| 18 | Alter Reality on Leyline Tyrant: unspent green mana stays | 612.1, 612.2, 500.5 | the green mana is lost | red mana, an unrelated word is changed |
| 19 | Rashmi lets a player cast a card of the library without paying, and the player pays one for Sphere of Resistance | 118.9, 601.2f, 601.2h, 608.2g | player view only, stops: `PlayerView autotap`, `IncompleteKnowledge` | without the Sphere |
| 20 | Mindclaw Shaman lets a player cast Shock from the hand of the opponent, and the player pays one for Thorn of Amethyst | 118.9, 601.2f, 601.2h, 608.2g | player view only, stops: `autotap has no payment` | without the Thorn |
| 21 | Glamerdye on Knight of Grace: hexproof from red | 612.1, 612.2, 702.11e | Shock may target it | an unrelated word is changed |
| 22 | Sleight of Mind on The Scarab God: the copied token is red | 612.1, 612.2, 707.9 | it is black | an unrelated word is changed |
| 23 | Sleight of Mind on Kiora, the Crashing Wave: her emblem makes a red Kraken | 612.1, 612.2, 114.2 | a blue one | an unrelated word is changed |
| 24 | Glamerdye on Queen Allenal of Ruadach: the added Soldier is red | 612.1, 612.2, 614.1a | it is white | an unrelated word is changed |
| 25 | Magical Hack on Genju of the Falls: "enchant Forest", and it leaves its Island | 612.1, 612.2, 303.4c, 704.5m | it stays | the same change while it is on the stack |
| 26 | Alter Reality on Rowan, Scion of War: a green spell costs less | 612.1, 612.2, 601.2f | the full price | a red spell without the change |

**Please take 19 and 20 first:** a common tax effect is enough to stop the game. The files 3 to 18 and 21 to 26 need a spell that changes a text.

## How wide each fault is

**1.** All 48 legendary Vehicles and Spacecraft of the packs with a power and toughness box. The other legendary cards are right.

**2.** The merged or melded commander is right on the way to the graveyard and to exile. Nobody is asked on the way to the hand or the library: *Unsummon*, *Boomerang*, *Into the Roil*, *Griptide*, with the commander on top or below, and for Brisela with either half as the commander.

**19 and 20.** "Without paying its mana cost" and a tax. The engine is right each time. Every landed case with a free cast was played again beside a tax with four more lands. Right in the view: 28 games with cascade, *Breaching Dragonstorm*. The view stops for:

| How the card is cast | Cards |
|---|---|
| from the library, after it was revealed or looked at | *Cosmic Cube*, *Djinn of Wishes*, *Leaf-Crowned Elder*, *Neera, Wild Mage*, *Plargg, Dean of Chaos*, *Powerbalance*, *Rashmi*, *Sunbird's Invocation*, *Surging Aether*, *Surging Dementia*, *Surging Flame*, *Surging Might*, *Surging Sentinels*, *Talent of the Telepath*, *Thrumming Stone*, *Treasure Keeper*, *Velomachus Lorehold* |
| from the hand of the opponent | *Mindclaw Shaman* |
| from exile, one of several cards or the first legendary card | *Collected Conjuring*, *Muse Vortex*, *Jodah, the Unifier* |
| from exile, a spell that was countered | *Transcendent Dragon* |

The message differs (`IncompleteKnowledge`, `InvalidObservation`, `RulesFault(ProgramEvaluation)`, `has no payment`), and a full mana pool does not help. Declining the cast is right.

**3 to 18 and 21 to 26: a text-changing spell reaches only some kinds of ability.** Each landed case of a card with a color word or a basic land type was played twice: with the word changed by a spell, and with a card whose text has the new word from the start. Both games must end alike. In 8,700 pairs both games ended alike, and in 5,600 both were refused. The spells are *Alter Reality*, *Glamerdye*, *Magical Hack*, *Mind Bend*, *Sleight of Mind* and *Whim of Volrath*. The kinds that keep the old word, with the cards that the comparison found (one card of each kind was checked by hand, that is the file):

| Kind of text | File | Cards |
|---|---|---|
| "each land is a Swamp", "all creatures are black", "is a black Zombie" | 3, 8 | *Angelic Armaments*, *Blade of the Oni*, *Blanket of Night*, *Darkest Hour*, *Nim Deathmantle*, *Possessed Aven*, *Barbarian*, *Centaur* and *Nomad*, *Repentant Vampire*, *Urborg*, *Yavimaya* |
| "becomes a blue Spirit" | 7 | the *Genju*, *Svogthos*, *Trickster's Elk*, *Wind Zendikon* |
| "search your library for a Forest card" | 4 | *Binding the Old Gods*, *Cartographer's Hawk*, *Flagstones of Trokair*, *Neverwinter Dryad*, *Roads Go Ever, Ever On*, *Skyshroud Claim*, *The Cave of Two Lovers* |
| tokens that the same ability sacrifices or exiles later | 5 | *Chandra, Flamecaller*, *Daring Piracy*, *Elemental Appeal*, *Feral Lightning*, *L'Rell*, *Lagomos*, *Thatcher Revolt*, *Thunderheads*, *Tidal Wave* |
| "gains protection from red" | 6 | *Crimson Acolyte*, *Grotesque Hybrid*, *Keeper of Kookus*, *Obsidian Acolyte*, *Opal Guardian*, *Questing Phelddagrif* |
| "activate only if you control two or more green permanents" | 9 | *Goblin Ski Patrol*, *Leechridden Swamp*, *Madblind Mountain*, *Mistveil Plains*, *Moonring Island*, *Sapseep Forest*, *Sea Troll* |
| "if you control a red permanent" in a trigger | 9 | *Bloodhall Ooze*, *Kederekt Parasite*, *Mirror-Sigil Sergeant*, the *Sanctuaries* of Apocalypse, *Shoreline Salvager*, *Slavering Nulls*, *Spectral Bears*, *Spectral Force* |
| "you don't lose unspent red mana" | 10, 18 | *Electro*, *Fangorn*, *Leyline Tyrant*, *Omnath*, *Ozai* |
| "blocks or becomes blocked by a blue creature" | 11 | *Amphibious Kavu*, *Ghost Hounds*, *Phyrexian Reaper*, *Phyrexian Slayer* |
| "reveal X white cards" | 12 | the five *Martyrs* of Coldsnap |
| devotion | 13 | the Gods of Theros, *Acolyte's Reward*, *Elspeth, Undaunted Hero*, *Karametra's Acolyte*, *Klothys's Design*, *Sanguimancy* |
| "creatures with forestwalk can be blocked" | 14 | *Crevasse*, *Deadfall*, *Gosta Dirk*, *Great Wall*, *Lord Magnus*, *Quagmire*, *Undertow*, *Ur-Drago* |
| "whenever you cast a black spell" until end of turn | 15 | *Mountain Titan* |
| "add {B} for each Swamp" | 16 | *Cabal Coffers*, *Crypt of Agadeem*, *Magus of the Coffers*, *Rofellos* |
| "can't be blocked by", "except by", "can't block", "can't attack unless a black creature attacks" | 17 | *Dauthi Horror*, *Dread Warlock*, *Elder Spawn*, *Firefright Mage*, *Fylamarid*, *Gibbering Hyenas*, *Lightning Mare*, *Manta Ray*, *Metathran Transport*, *Plague Mare*, *Prowling Nightstalker*, *Sacred Knight*, *Scarred Puma*, *Shield Mare*, *Surge Mare* |
| "hexproof from", "can't be the target of red spells" | 21 | *Fiendslayer Paladin*, *Garruk's Harbinger*, *Knight of Grace*, *Knight of Malice*, *Mercenary Informer*, *Rebel Informer*, *Suq'Ata Firewalker* |
| a copy "except it's a black Zombie" | 22 | *Anikthea*, *Ardyn*, *Dino DNA*, *God-Pharaoh's Gift*, *Lazotep Quarry*, *Preston*, *Ratadrabik*, *The Jolly Balloon Man*, *The Scarab God* |
| the text of an emblem | 23 | *Ajani, Adversary of Tyrants*, *Kiora, the Crashing Wave*, *Liliana, the Last Hope* |
| tokens that replace or join other tokens | 24 | *Chatterfang*, *Divine Visitation*, *Draconic Visitor*, *Queen Allenal*, *Quina* |
| "enchant Island" of an Aura that is attached already | 25 | the *Genju* |
| "spells that are black cost less" of a resolved ability | 26 | *Rowan* |

**Right with a text change:** protection and landwalk of the card itself, "destroy target nonblack creature", common tokens (also from death triggers), *Baru*, *Emerald Medallion*, *Gloom*, *Ivory Guardians*, *Sea Monster*, *Sea Serpent*, *Shield of Duty and Reason*, *Staff of Titania*, "target creature becomes blue", *Corrupted Roots*, and *Rakdos Guildmage*, whose token is exiled later.

## What shows nothing new

- **Commander tax:** about 3,470 faces of legendary creatures from the command zone with exact mana, one more and one less. Partners have separate taxes, a countered commander is taxed, a cast from the hand is not.
- **Color identity:** *Command Tower*, *Arcane Signet* and *Commander's Sphere* against about 3,300 legendary cards.
- **21 damage by one commander:** once and in parts, two commanders with 11 each, stolen, doubled, double strike, copied (*Mirrorweave*), turned into a Frog, face down, merged, after a change of zones, with *Platinum Angel* and *Worship*.
- **Whose commander:** 366 landed games with another owner, another controller, or no commander.
- **Costs:** each landed cast beside a tax and beside *Planar Gate*, about 7,000 tests that one mana less is refused.
- **A keyword twice on one creature:** 30 keywords. The triggers come once for each, lifelink, infect, wither and double strike count once, numbers add up.
- **Double-faced, prototype and face-down cards:** *Ixidron* beside 15 double-faced creatures, copies of prototyped spells, *Mirrorweave* on a face-down creature.
- *Oubliette* (610.4), a replaced draw of *Sindbad* (614.11b), doubled life totals.
