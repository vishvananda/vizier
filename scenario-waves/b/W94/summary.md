# Ninety-fourth wave of host B (W94)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Eleven surveys without new cases.

Eight surveys played the shorter rulings from before 2013 (about 1,800 rulings and variations of them). Three more surveys played one theme each: the order of continuous effects, a replacement effect that asks in the middle of a resolution, and one event or two. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Lush Growth makes Urborg, Tomb of Yawgmoth a Mountain, Forest, and Plains, and a Forest is no Swamp any more | 305.7, 613.8a | the Forest is still a Swamp | Spreading Seas |
| 02 | Conversion entered before Prismatic Omen, and a Forest is only a Plains | 613.8a, 613.8b, 305.7 | it is a Forest and a Plains | Conversion entered last |
| 03 | Conversion entered before Blood Moon, and Adarkar Wastes and Stomping Ground are only Plains | 613.8a, 613.8b, 305.7 | Stomping Ground is a Mountain | Conversion entered last |
| 04 | Aether Web is on Soltari Foot Soldier, which has shadow, and it cannot block Soltari Priest | 702.28b, 609.4, 509.1b | the block is accepted | Aether Web on Grizzly Bears |
| 05 | Abundance replaces the draw of Merfolk Looter, and A takes Shock before the discard and discards it | 614.6, 608.2c, 121.6b | the discard is asked before the draw | the answer "no" |
| 06 | Both colors were spent on Dawnglow Infusion with X = 3, and Angel of Vitality adds 1 life only once | 119.10, 614.1a, 608.2c | 28 life and not 27 | only green was spent |
| 07 | Cytoshape makes Grizzly Bears a copy of Lurebound Scarecrow, no color was chosen for the copy, and it is not sacrificed | 607.5a, 603.8 | the copy is sacrificed | Clone, for which white was chosen |
| 08 | Bestial Menace creates three different tokens at once, and Peregrin Took adds one Food | 614.6, 616.1, 608.2c | three Foods | Raise the Alarm |
| 09 | Archetype of Imagination takes flying from Serra Angel, Sephara, Sky's Blade does not make it indestructible, and Murder destroys it | 113.11, 613.1f, 613.8a | the Angel stays | Gravity Sphere |
| 10 | Eureka puts Clone onto the battlefield, and Clone copies Hill Giant | 614.12a, 707.5 | **the game cannot go on**: each answer is refused, and the view stops with `IncompleteKnowledge` | Voice of All |

**Please take 10 and 08 first, then 05, then 01 to 03 together, then 09, 07, 06 and 04.** 08 to 10 of W91 (*Swords to Plowshares, Crib Swap*) and the umbra armor files of W93 (04, 05, 07) still come before all of these.

## The width of the faults

- **01 and 02 have one cause: an effect that gives several basic land types is taken apart into one effect for each type**, and other effects come in between. 01: also *Yavimaya, Cradle of Growth*. *Spreading Seas, Sea's Claim* and *Nylea's Presence* are right there. 02: also *Dryad of the Ilysian Grove, Nylea's Presence, Leyline of the Guildpact* and *Lush Growth* on an Island, and *Glaciers* in the place of *Conversion*.
- **03: the dependency belongs to the whole effect (613.8a), but the engine decides it for each object.** *Blood Moon* makes *Adarkar Wastes* a Mountain and so changes what *Conversion* applies to. *Conversion* waits, also for *Stomping Ground*, which was a Mountain before. Also *Glaciers* with *Magus of the Moon*, and *Dralnu's Crusade* with *Conspiracy* or *Standardize* (Goblin): the *Raging Goblin* beside *Grizzly Bears* must be a Zombie too. When nothing else is in play than the *Stomping Ground* or the *Raging Goblin*, the timestamps decide, and the engine is right.
- **Right in both orders:** *Conversion* with *Spreading Seas* or *Evil Presence*; *Life and Limb* with *Prismatic Omen, Lush Growth, Yavimaya* and *Blood Moon*; *Opalescence* with *Enchanted Evening*; *Titania's Song* and *March of the Machines* with *Mycosynth Lattice*; *Kormus Bell* and *Ambush Commander* with *Urborg* or *Yavimaya*; *Ashaya, Soul of the Wild* with *Blood Moon*.
- **04:** also *Aetherflame Wall* with *Dauthi Trapper*. The rulings of both cards (2006-09-25) say it.
- **05:** with an empty hand nothing is discarded. Also *Brainstorm* (two cards go back before the draw), *Sift, Careful Study*, and with *Sages of the Anima, Archmage Ascension* and *Words of Wind*. In a survey also *Words of Waste, Faithless Looting* and *Spellbound Dragon*, whose ruling (2009-05-01) says it. Right: *Divination* and *Night's Whisper*; in a survey dredge, *Notion Thief* and *Enduring Renewal*.
- **06:** the ruling (2008-05-01) says that an ability "will trigger just once". In a survey also *Ajani's Pridemate, Cliffhaven Vampire* and *Epicure of Blood*.
- **07:** in a survey also with *Mirrorweave, Unstable Shapeshifter* and *Cemetery Puca*, which the ruling of *Lurebound Scarecrow* (2008-05-01) names. In the same survey copies of *Nyxathid, Diamond Mare* and *Voice of All* without a choice are right.
- **08: when an effect that replaces tokens is on the battlefield, the kinds of tokens of one instruction are created one after the other.** Also *Forbidden Friendship* with *Peregrin Took*. "One or more tokens" triggers once for each kind: *Marneus Calgar* draws three cards for *Bestial Menace* and not one, *Cloakwood Swarmkeeper* gets three counters, and this also with *Xorn*, which changes nothing there, and with a *Xorn* of the opponent. In a survey also *Academy Manufactor, Divine Visitation, Chatterfang, Worldwalker Helm* and nine more, and *Mascot Exhibition, Trostani's Summoner* and *Specimen Collector*. Right: *Parallel Lives*, and one *Treasure* with *Academy Manufactor*; in a survey seven more effects that double or triple.
- **09: what an *Archetype* takes away is gone for its own look, but another effect still sees it.** Also *Kwende, Pride of Femeref* with *White Knight* and with *Angelic Destiny* beside *Archetype of Courage* (double strike), *Flight* on *Grizzly Bears* with *Sephara*, and *Radiant, Archangel*, which counts a *Serra Angel* that cannot fly. Right: *Favorable Winds* and *Gravity Sphere*; in a survey *Canopy Claws* and *Colossus Hammer*.
- **10:** *Clone* and *Phyrexian Metamorph*. Neither a name, a number, a list nor "no" is accepted. In a survey also *Phantasmal Image, Vesuva, Sculpting Steel, Copy Enchantment, Mirrormade, Spark Double, Vesuvan Doppelganger, Stunt Double* and *Body Double*. Right: *Show and Tell* with *Clone*, and a *Clone* without a creature to copy.

## A file of an older wave is withdrawn

**W83 08 was wrong, and the engine is right in that game.** The only land was a *Mountain*. *Conversion* applies to it with and without *Prismatic Omen*, so neither effect depends on the other, and the newer one wins. 02 and 03 of this wave are the right cases.

## Known faults that are wider

- **W77 11, a state that is true only for a moment:** also without a blink. *Rapid Hybridization* and *Beast Within* destroy the only other creature and make a token, and *Emperor Crocodile* must be sacrificed (own). Also *Covetous Dragon* with *Flicker of Fate* and *Shape Anew*, and *Dandân* with *Ruin Ghost* (own); in a survey *Pongify, Sea Serpent, Barbarian Outcast, Synod Centurion* and *Tethered Griffin*.
- **W37 07, a paid buyback beside another effect for the same card:** also *Cast Through Time*. *Capsize* is exiled, and nobody is asked (own); in a survey *Shattering Pulse* and *Searing Touch*.
- **W35 16, two effects for the same counters:** *Doubling Season* and *Hardened Scales* with *Hunt the Weak* and *Courage in Crisis*. Nobody is asked, and there are always four counters (own). In a survey also *Lifecrafter's Gift, Outmuscle* and *Felling Blow*: an instruction follows the counters. *Battlegrowth*, where nothing follows, asks.
- In surveys: W65 03, *Magical Hack* also on *Yavimaya, Cradle of Growth* and *Life and Limb*; W69 13, *Library of Leng* also with *Lord Windgrace, Seasoned Pyromancer* and *Thirst for Knowledge*; W75 08, *Holy Strength* with *Mycosynth Lattice* and *March of the Machines*; W84 10, *Cankerous Thirst*; W92 01, two copies of *Furnace of Rath*.

## Not decided

- **When a permanent becomes a copy, which timestamp do the copied static abilities have?** *Mirage Mirror* becomes a copy of *Nature's Revolt* after *Living Lands* has entered: is the Forest a 2/2 or a 1/1? The engine uses the time when the *Mirror* entered. 613.7a says "or the timestamp of the effect that created the ability, whichever is later", and this can mean the copy effect. No ruling decides it, so there is no file.
