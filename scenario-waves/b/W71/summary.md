# Seventy-first wave of host B (W71)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B56`. An attack without new cases. The next wave uses main `bd73518ccd5`.

Four things were done. Every card was cast beside *Omniscience*, for free and paid. In the landed games the draws were replaced, the spells left the stack in five ways, and creatures left combat in five ways. The free casts of a resolving spell were done with {X} and from other zones. And the next 120 cards were attacked ruling by ruling. Each reported fault was checked again with other scripts and other cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Sram's Expertise casts Supply without paying its mana cost, and X is 0 | 107.3b, 709.3, 608.2g | `engine fault: spell_definition` | an Adventure with {X} |
| 02 | Omniscience lets a player cast Ysgard's Call without paying its mana cost, and X is 0 | 107.3b, 715.3, 118.9 | `engine fault: program_evaluation` | the mana cost is paid |
| 03 | Omniscience lets a player cast Supply without paying its mana cost, and X is 0 | 107.3b, 709.3, 118.9 | refused: `cannot_pay` | Demand, the other half |
| 04 | Omniscience lets a player cast Toxic Deluge without paying its mana cost, and they pay 2 life for X | 107.3a, 118.8, 118.9 | the free cast is not offered | the mana cost is paid |
| 05 | Omniscience lets a player cast Sickening Dreams without paying its mana cost, and they discard two cards for X | 107.3a, 118.8, 118.9 | only X = 0 is possible | the mana cost is paid |
| 06 | Mizzium Transreliquat equips Grizzly Bears as a copy of Bonesplitter, becomes a copy of Sol Ring and then of Bonesplitter again: the Bears are 2/2 | 704.5p, 707.2 | it is still attached | it never equipped the Bears |
| 07 | Chimeric Mass with three charge counters becomes a creature beside Humility and is 3/3 | 613.7a, 613.1f, 613.4b | it is 1/1 | Humility enters later |
| 08 | Chimeric Mass is a creature, Dress Down enters and takes its abilities, and the Mass dies with toughness 0 | 208.5, 704.5f, 613.1f | it stays, without power and toughness | Cultivator Colossus |
| 09 | Thought Reflection doubles all three draws of a draw step with Sylvan Library | 614.1a, 614.11, 121.2 | four cards instead of six | Divination |
| 10 | Words of War replaces one of the two draws of Sylvan Library, and the rest of the ability still happens | 614.11, 614.6, 608.2c | `engine fault: program_evaluation` | Divination |
| 11 | The only creature is exiled with Cloudshift and returned, and Drop of Honey is sacrificed | 603.8, 603.2 | nothing triggers | the creature dies |
| 12 | Saving Grace moves to Fortress Crab after its ability has resolved, and the Crab takes the damage of Shock | 614.9, 303.4, 611.2c | the first creature takes it | it does not move |
| 13 | March of the Machines leaves, and Bonesplitter remains a Frog creature enchanted by Amphibian Downpour | 613.1d, 704.5m, 303.4c | the Aura goes to the graveyard | while the March stays |
| 14 | An opponent draws two cards and leaves the game, and Thought Sponge enters with two counters | 800.4a, 614.1c, 608.2i | no counter | the opponent stays |
| 15 | Temporal Mastery is on top of the library, and the player dredges Stinkweed Imp instead of drawing it | 702.52a, 614.11, 702.94a | dredge is not offered, the card is drawn | a Forest is on top |
| 16 | The first of four cards drawn with Divination beside Thought Reflection is Temporal Mastery, and the player keeps it in hand | 702.94a, 614.11, 614.1a | **the game is stuck**: the engine asks and refuses every answer; the player view stops | without Thought Reflection |
| 17 | B takes a mutating Dreamtail Heron with Aethersnatch, and it merges with Grizzly Bears, which A controls | 702.140a, 702.140c, 115.7d | `engine fault: program_evaluation` | the Heron is cast normally |
| 18 | A pays {1} for Mentor of the Meek and dredges Stinkweed Imp instead of drawing a card | 702.52a, 614.11, 608.2c | **an endless loop, the process never answers** | no dredge card in the graveyard |
| 19 | A pays {1} for Durable Handicraft beside Doubling Season and Hardened Scales, and Memnite gets four counters | 614.1a, 616.1f, 122.6 | **an endless loop, the process never answers** | only Doubling Season |
| 20 | Omniscience lets a player cast Explosive Derailment for only the {2} of its spree mode | 702.172a, 118.8, 118.9d | player view only, refused: `InvalidAction` | the full cost could be paid too |
| 21 | B takes Tormenting Voice with Commandeer after A has discarded a card for it, and B draws two cards | 112.2, 608.2c, 601.2b | player view only, stops: `Graph(IncompleteKnowledge)` | a creature is sacrificed as the cost |

**Please take 18 and 19 first.** The engine never answers again, and one core stays busy. The pieces are played in many decks. Then 16 and 15, since each miracle card on top of the library can meet them, and 9. Then the other stops of the engine, 1, 2, 10 and 17.

## How wide each fault is

**18 and 19: each "you may pay {N}. If you do, ..." whose result asks the player about a replacement effect.** The loop starts before the payment is offered.
- One card that asks is enough: a card with dredge in the graveyard, or *Abundance*.
- So are two different effects for the same draw: *Thought Reflection* with *Alhammarret's Archive*, two *Notion Thieves*, *Notion Thief* with *Hullbreacher*, *Possessed Portal* with *Thought Reflection*. Two equal *Thought Reflections* are right.
- Seen with *Mentor of the Meek, Lunar Mystic, Inheritance, Lifecrafter's Bestiary, Horizon Spellbomb, Nihil Spellbomb, Panic Spellbomb, Symmetry Matrix, Hired Heist* and *Oloro, Ageless Ascetic*, and for counters also with *Emiel the Blessed*.
- Spells and triggered abilities that draw without a payment (*Divination, Beast Whisperer*) ask correctly. A payment of life (*Erebos, Bleak-Hearted*), a discard and a sacrifice do not loop when they are offered.

**16: a miracle card is the first card of the turn, and an effect doubles the draws of a spell or ability.** Also *Bonfire of the Damned* and *Devastation Tide*, also *Teferi's Ageless Insight*, and the reveal of *Inquisitor Eisenhorn*.

**15: the draw of the draw step cannot be replaced when a miracle card is on top**, by no effect: *Possessed Portal* does not stop it, and *Thought Reflection* does not double it. *Inquisitor Eisenhorn* does the same with each card. Draws of spells are right, and so are *Primitive Etchings*, *Rowen* and *Keranos, God of Storms*.

**9: the two additional draws of Sylvan Library.** No effect without a choice reaches them: *Notion Thief, Hullbreacher, Possessed Portal, Alhammarret's Archive, Teferi's Ageless Insight*. So A draws all cards beside *Notion Thief*. *Jeweled Bird* has the same fault. **10:** also *Words of Waste*, used once or twice.

**1:** also *Crime // Punishment, Heaven // Earth* and *Expansion // Explosion*, and *Muse Vortex* instead of the Expertise. Cascade into *Supply // Demand* is right. **2:** also *At the Door, Follow Him* and *Exude Toxin*. **3:** also *Punishment, Heaven* and *Explosion*. **4:** also *Vicious Rivalry, Fix What's Broken, Bond of Agony, Fire Covenant* and *Hatred*. **5:** also *Channeled Force, Firestorm, Immoral Bargain* and *Eliminate the Competition*. Two of these cards have a ruling that names exactly this.

**6:** also *Mirage Mirror* on two turns. **7:** also *Svogthos, the Restless Tomb* and *Myth Realized*, and all three have no power and toughness when *Dress Down* was there before. **8:** the same three cards.

**11: each state trigger when the condition is true only for a moment.** *Porphyry Nodes, Dandân, Emperor Crocodile, Mana Vortex, Serendib Djinn, Barbarian Outcast* and *Tethered Griffin* also miss it. The ruling of *Drop of Honey* names exactly this.

**12:** if the first creature has left the battlefield, the player takes the damage. **13:** also *Darksteel Mutation*, and a crewed Vehicle at the end of the turn. **14:** also when the opponent loses with 0 life.

**17:** also *Migratory Greathorn, Parcelbeast* and each other mutating spell of the landed games. **20:** also tiered spells (*Fire Magic, Ice Magic, Thunder Magic, Restoration Magic, Vincent's Limit Break*) and each spree spell that was tried (13). **21:** each spell that is cast by discarding a card: also retrace (*Call the Skybreaker*), jump-start (*Radical Idea*), *Cathartic Reunion*, and *Rona, Sheoldred's Faithful* from the graveyard. Casts that sacrifice or exile cards are right.

## What shows nothing new

- **Every nonland card beside Omniscience, five packs:** about 30,500 free casts work. All that fail are in the files 02 to 05 and 20.
- **One creature leaves combat in five ways in a landed game** (removed, phased out, exiled, returned, taken): 7,400 games in one pack. All five ways must end alike. 179 did not, and each has its reason in the card: a trigger when the creature leaves the battlefield, an attack trigger that came back, a creature that fights on. The only stop is W70 17.
- **The source of an effect phases out in a landed game, and a round goes on:** 9,500 games in one pack. The only stop is W70 17.
- **A spell leaves the stack in four ways in a landed game** (countered, returned, exiled, on top of the library): 6,500 comparisons in one pack, all equal. The fifth way, another controller, shows files 17 and 21.
- **First and double strike gained or lost during combat, two effects that turn a creature face down, effects by name on face-down creatures, bestow with phasing, tokens that attack under another player:** all right.
- **120 cards ruling by ruling:** about 500 scripts, nine faults.

## Known faults in a new form

- **W70 06 and 11** (a card with several ways is cast for free during a resolution): *Torrential Gearhulk* and *Bring to Light* never allow it, and *Isochron Scepter* only when the normal cost could be paid.
- **W70 16** (the target of a free modal spell): also *Isochron Scepter* and *Karai's Technique*.
- **W70 08** (a God counts its own mana symbols as it enters): also *Athreos, God of Passage* and *Phenax, God of Deception*.
- **W69 07** (an effect "for as long as" ends when its source phases out): *Awakener Druid* leaves the Forest a creature, and *Rust Tick* does not let the artifact untap.
- **W67 11:** *Radiant Performer* does not copy a spell whose two "target" words name the same object or player (*Prismari Command, Quandrix Command*).

## Not decided

- *Curse of Opulence* with three players: the attacked player leaves while the trigger waits. The attacker still gets a Gold token. The rulings do not say it.
- *Bloodcrazed Goblin* with three players: the only opponent who was dealt damage has left the game, and the Goblin can still attack.
