# Hundred and second wave of host B (W102)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Thirteen surveys without new cases.

Nine surveys were machine sweeps over all landed cards of a kind: plain sentences against what happens in the game, conditions on both sides of their limit, target phrases, illegal answers to every question, temporary effects to their end, abilities in quotation marks, filters for cards outside the battlefield, ways of casting against everything that looks at a cast, and the rare values of every choice. Two played cards with two parts by every permission to cast them. Two played the landed cards with the longest texts, one by one.

Each reported fault was checked again with other scripts. "Own" marks these games; the other widths come from the surveys.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| File | What must happen | Rules | Engine | Right |
|---|---|---|---|---|
| 01 | Grizzly Bears are cast by the discover ability of Geological Appraiser, and Keeper of Secrets deals 2 damage to B | 701.57a, 603.3d | only the player view: it stops when the waiting trigger asks for its target (`IncompleteKnowledge`) | cascade of Bloodbraid Elf |
| 02 | Treasure Keeper reveals Pure and Simple with mana value 6 and then Grizzly Bears, and only Grizzly Bears can be cast | 202.3d, 709.4b, 608.2c | Simple can be cast without paying | Grizzly Bears chosen |
| 03 | Bonecrusher Giant was plotted, and on a later turn A casts it as Stomp | 702.170d, 715.3 | refused: the Adventure is not offered | the creature is cast |
| 04 | Watery Grave is played from the top of the library with Bolas's Citadel, and A pays 2 life for it | 614.12, 305.1 | only the player view: the view of the opponent stops (`IncompleteKnowledge`) | Watery Grave from the hand |
| 05 | Tarmogoyf with power 1 is the top card of the library under Assemble the Players, and A casts it | 604.3, 601.3e | only the player view: the view of A stops (`offer.library_source`) | Runeclaw Bear |
| 06 | Mogg Flunkies is alone in the pile of Camouflage, so it does not block Craw Wurm | 509.1b, 506.5 | it blocks | Mogg Flunkies and Hill Giant in one pile |
| 07 | Lukka is cast from the graveyard with Underworld Breach, and three other cards must be exiled for it | 702.138a, 601.2h | only the mana is paid, and nothing is exiled; the player view stops (W66 02) | Hill Giant with three exiled cards |

**Order.** 10 of W101 and 16 of W100 stay first. **Then 04:** a shock land from the top of the library with *Bolas's Citadel, Radha, Heart of Keld* or *Experimental Frenzy* stops the game of the opponent, and such decks are common. **Then 07:** a card comes back again and again without its full cost. Then 01 (with W56 09), 05, 02, 03 (with W82 14 and W87 16) and 06.

## The width of the faults

- **01:** in a survey also *Trumpeting Carnosaur, Daring Discovery* and *Primordial Gnawer*, and as the trigger *Mana Cannons, Kaervek the Merciless* and the order of *Vega, the Watcher* and *Pia Nalaar*. Right: one waiting trigger without a target, cascade with the same triggers, and the card put into the hand.
- **02:** *Greenhouse // Rickety Gazebo* and *Beanstalk Giant // Fertile Footsteps* (own). In a survey also *Supply // Demand, Flesh // Blood*, and *Plargg, Dean of Chaos* with *Torrent Sculptor*. Right: *Hill Giant* is refused, and *Jodah, the Unifier* with *Kolvori, God of Kinship* (own); cascade and discover.
- **03:** in a survey also *Jace Reawakened, Make Your Own Luck* and *Aven Interrupter*, and three Omen cards; *Ice Cauldron* does not offer the Adventure either. Right: *Hauken's Insight, Rona, Disciple of Gix, Light Up the Stage, Act on Impulse, Oracle's Vault*, and split and modal cards that were plotted.
- **04:** *Radha, Heart of Keld* and *Experimental Frenzy* with *Watery Grave* and *Thriving Isle* (own). In a survey also *Glarb, Calamity's Augur*, and *Steam Vents, Cavern of Souls* and the back face of *Witch Enchanter*. Right: *Forest*, and *Future Sight* and *Oracle of Mul Daya*, which reveal the top card; *Colfenor's Plans* with *Watery Grave* from face-down exile (own).
- **05:** *Maro* and *Nightmare* under *Assemble the Players*, and *Maro* with power 5 under *Thundermane Dragon* (own). In a survey also *Molimo, Maro-Sorcerer, Dungrove Elder, Beanstalk Giant, Crusader of Odric, Pack Rat* and *Lord of Extinction*. It stops as soon as A could pay for the card. Right: *Vizier of the Menagerie* with *Tarmogoyf* (own).
- **06:** *Okk* and *Ember Beast* (own). In a survey also *Jackal Familiar, Craven Hulk, Loyal Pegasus, Bonded Horncrest* and *Orcish Conscripts*. Right: a normal block by one of them alone is refused (own).
- **07:** *Six*: no land is discarded (own). In a survey also *Confession Dial* and *Deeproot Historian*, and *Sword of the Realms, The Prismatic Bridge, Echoing Equation* and a prototype cast. Right: the front face without the cost is refused (own). With the three cards named, the back face is refused (W66 32).

## Known faults that are wider

- **W92 04 and 08 of W101** (fewer new targets for a copy): neither a trigger nor divided damage is needed. *Lithoform Engine* stops the engine with the ability of *Joraga Auxiliary* and with the spell *Into the Void* (own). In a survey also *Strionic Resonator* with *Generous Patron, Illusionist's Bracers, Thousand-Year Storm, Double Vision* and *Bonus Round*. *Twincast* refuses rightly.
- **W90 04** (a copy that is cast has the wrong face): also the right half of a split card. *Renegade Bull* copies *Rough // Tumble*: *Tumble* is named Rough and has mana value 2, so *Spell Snare* may counter it and *Disdainful Stroke* may not (own). In a survey also *Arcane Proxy* with *Wear // Tear*.
- **W82 14** (rebound and suspend do not offer the Adventure): also the back of a modal card, *Augmenter Pugilist* and *Torrent Sculptor*. **W87 16, W66 17 and W66 18:** also Omen cards. From a survey.
- **W86 05 and W86 19** (the card is read and not the spell): also protection from a card type. *Stomp* may target a player protected from instants by *Serra's Emissary*, and then does nothing (own).
- **W65 07 and W65 08** (a changed color word): *Mind Bend* on *Darkest Hour* leaves all creatures black (own). In a survey also *Kormus Bell*.
- **W83 03** (a split card has only the first half's color): also *Liliana's Spoils, Tezzeret's Gatebreaker, Sarkhan's Dragonfire, Ajani's Influence, Culmination of Studies, Inquisition, Sacred Guide* and *Niv-Mizzet, Supreme*. From surveys.
- **07 of W100:** also *Geist-Fueled Scarecrow*. **W80 01:** also *Aven Interrupter* and the Scarecrow. **W96 01:** also *Gaddock Teeg*. **W67 01:** also *Echoing Equation* and *Revel in Silence*. **W67 19:** also *Melek, Izzet Paragon* and *Elsha of the Infinite*. **W69 07:** also *Aladdin, Vedalken Shackles* and *Old Man of the Sea*. From surveys.

## What was right

- **Plain sentences:** about 10,000 effects, statics and trigger conditions (tokens, damage, life, cards, counters, mana, size), 1,800 activation costs and 850 keywords, each compared by machine with the printed text. No fault. About 15,000 more abilities were too complex for this reader.
- **Conditions:** about 2,000 lines with a different result on the two sides of their limit; no fault. About 1,000 more had the same result on both sides, and most of these were not read one by one.
- **Target phrases:** 573 of 1,107 different ones against 60 to 180 objects each, about 36,700 attempts; no fault.
- **Illegal answers:** about 6,300 to twenty kinds of questions; only the family of W92 04.
- **Temporary effects:** about 3,200 followed to their end; only the known fault with a source that phases out.
- **Abilities in quotation marks:** about 700 of 742 different ones; no fault.
- **Rare values of a choice:** about 4,000 games; no new fault.
- **Filters for cards outside the battlefield:** 521 of 998 phrases; only 02 and W83 03.
- **Cards with two parts:** about 1,600 pairs with a permission to cast; the rest is right.
- **The longest texts:** 128 of 360 cards, about 400 games; 03 and 06.

## Not decided

- ***Camouflage* and "can't be blocked by more than one creature"** (*Charging Rhino*): with two creatures in the pile nobody blocks. "Each creature that can block does so" can be read in both ways.
- ***Lier, Disciple of the Drowned* and the instant or sorcery back of a modal creature card:** 712.8a looks at the front face in the graveyard, 601.3e at the spell that would be cast. There is no ruling.
