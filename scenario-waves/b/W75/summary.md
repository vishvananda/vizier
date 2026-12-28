# Seventy-fifth wave of host B (W75)

28 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B60`. An attack without new cases.

The next 120 cards were attacked ruling by ruling. Then more rules without a case were tried: copies of bestowed spells, abilities that cannot be had, names of objects without a name, abilities that resolve a second or third time, radiation, Roles, and draw limits. A survey let effects put cards onto the battlefield that ask something, and answered the question. Each reported fault was checked again with other scripts and other cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Alive // Well is cast fused: a Centaur enters, and A gains two life for each creature | 702.102a, 702.102d, 608.2c | **the game stops**: `program_evaluation` | Well alone |
| 02 | Double Major copies Nyxborn Wolf, which was cast as a creature spell | 707.10, 702.103a, 702.103b | **the game stops**: `program_evaluation` | a copy of Grizzly Bears |
| 03 | The Borg Queen assimilates Clone, and it enters as a copy of Hill Giant | 614.12a, 614.1c, 608.2c | **the game stops**: `unsupported_spell_program` | Borg Queen, Perfection Manifest assimilates the same Clone |
| 04 | Collective Effort destroys Temporary Lockdown, and the returned Grizzly Bears get a counter too | 610.3, 608.2c | they return without a counter | a creature that was not exiled gets its counter |
| 05 | A has drawn a card, and beside Spirit of the Labyrinth cannot choose to draw two more with Sylvan Library | 121.2b | A may choose it and draws both cards | A does not choose it |
| 06 | Willbender is cast face down, and three artifacts pay for it because Inspiring Statuary gives it improvise | 702.37c, 708.4, 702.126a | refused: `cannot_pay` | Hill Giant with the same three artifacts |
| 07 | Electrodominance lets A cast both halves of Profit // Loss from the hand | 702.102a, 702.102b, 118.9 | refused: `chosen modes are not eligible` | Profit alone |
| 08 | With Mycosynth Lattice, March of the Machines makes the attached Pacifism a creature, and it goes to the graveyard | 303.4d, 704.5m | it stays attached | the same without the Lattice |
| 09 | Ram Through deals six damage to Gideon Blackblade, a 4/4 creature with two loyalty: four are excess damage | 120.4a, 120.10 | two are excess damage | Gideon with five loyalty |
| 10 | B casts Jump beside Archetype of Imagination: the Bears do not gain flying, and they cannot block after the Archetype has left | 113.11, 611.2c | they fly and block | Jump after the Archetype has left |
| 11 | Painter's Servant loses its abilities, and Hill Giant stays black and red | 613.6, 613.1e, 613.1f | the Giant is only red | another creature loses its abilities |
| 12 | Painter's Servant makes the face-down spell red, and Nightscape Familiar reduces its cost | 702.37c, 708.4, 601.2f | refused: `cannot_pay` | the chosen color is green, and the spell costs three |
| 13 | Evil Twin copied a face-down creature, has no name, and is no target of its own ability | 201.2a, 708.2a | it is a target | a Twin with a name |
| 14 | Grizzly Bears of A phased out under the control of B, B left the game, and they phase in when the turn of B would have been over | 702.26n, 800.4a | they never phase in | they phased out under the control of A |
| 15 | Jacob Frye copies Eagle Vision, and A casts the copy for its freerunning cost with two Islands | 702.173a, 707.12, 601.2b | refused: `cannot_pay` | Demilich and the overload cost of Cyclonic Rift |
| 16 | B has Kopala, Warden of Waves, and A cannot channel Touch the Spirit Realm on it with only two mana | 602.2b, 601.2f | A pays two mana and exiles it | the ability of Prodigal Sorcerer costs two more |
| 17 | Teferi, Mage of Zhalfir gives Dryad Arbor flash, and A plays it in the declare attackers step | 702.8a, 305.1 | refused: `land_timing` | A plays it in the main phase |

**Please take 01 to 03 first,** because the game cannot go on. Then 04 and 06, which concern many cards.

## How wide each fault is

**01:** with or without another creature. Eleven other split cards that were cast fused are right. An ability of one permanent with the same two sentences is right as well.

**02:** also *Boon Satyr, Nyxborn Rollicker, Chromanticore, Nighthowler, Nyxborn Hydra* and *Springheart Nantuko*, and also when *Lithoform Engine* makes the copy. A copy of the bestowed Aura spell is right.

**03:** also *Voice of All, Adaptive Automaton* and *Gorger Wurm*, with the message `event_apply`. Cards that ask nothing are right.

**04: "until this leaves the battlefield" ends only after the whole spell has resolved.** A ruling of the card names it. Also with *Touch the Spirit Realm*, and also when *Austere Command* destroys the enchantments and then the small creatures: the returned Bears survive. *Oblivion Ring* has a triggered ability and is right.

**05:** also beside *Narset, Parter of Veils*, and *Notion Thief* of the opponent gets none of the two cards. W71 10 has the same ability with *Words of War*. Beside the Spirit, *Drelnoch* may still choose to draw two cards and then draws one; by 121.2b the choice is not possible.

**06: a face-down spell does not get improvise, convoke or delve from another object.** Also *Archway of Innovation, Wand of the Worldsoul, Eirdu, Carrier of Dawn* and *Teval, Arbiter of Virtue*. Affinity from *Sami, Wildcat Captain* and *Saheeli, the Gifted* is right, and so is flash from *Savage Summoning*.

**07:** also *Alive // Well* and *Far // Away*, and also *Great Intelligence's Plan*. *Brain in a Jar* does not offer the card at the mana value of both halves. A ruling of *Far // Away* names it.

**08:** a ruling of the Lattice names it. Also *Rune of Might*, and also when the March is there first. *Bonesplitter* that becomes a creature is right.

**09:** also *Flame Spill*: 4 damage to a Gideon with two loyalty, and his controller gets none of the two.

**10:** a ruling of the Archetype names it. A flying counter that was put in the meantime does work after the Archetype has left, and that is right.

**11:** the color part of W74 06.

**12:** the face-down permanent has the color. *Helm of Awakening* reduces the face-down spell rightly, and so the color is missing only while the cost is counted.

**13:** another face-down creature is refused as a target, and that is right. *Maelstrom Pulse, Bile Blight* and *Echoing Truth* treat face-down creatures rightly.

**14:** a ruling of *Spectral Adversary* names it. The same when the player leaves later.

**15: freerunning, spectacle and evoke are not offered for a copy that is cast.** Also *Demilich* with *Light Up the Stage*, and *Kaervek, the Punisher* with *Shriekmaw*. With enough mana the engine takes the mana cost without a question. The file answers the question for the cost as it is answered for overload.

**16: a tax that depends on the target does not see abilities from the hand or the graveyard.** Also the scavenge abilities of *Slitherhead* and *Dreg Mangler*. *Suppression Field, Tithe Taker* and *Zirda, the Dawnwaker* change the cost of such abilities rightly.

**17:** a ruling of the Arbor names it. Also while a spell is on the stack.

## Small packs

An improvise, convoke or delve that a **static ability** gives works only when some card of the pack has the keyword printed. A pack of *Inspiring Statuary*, *Grizzly Bears* and *Forest* refuses the landed case `MKC/inspiring-statuary` with `cannot_pay`; with *Fen Hauler* in the pack it passes. The same holds for *Teval, Arbiter of Virtue, Chief Engineer* and *Eirdu, Carrier of Dawn*. No file was written, because a scenario cannot choose its pack.

## Known faults that were met again

- W53 05 with *Feasting Hobbit*; W58 06 with 13 more cards that put a creature with devour onto the battlefield; W58 07 with *Wake to Slaughter* and *Clone*.
- W66 15 with *Snapcaster Mage* and *Flesh // Blood*; W70 09 with *Endless Detour*, which puts a merged creature on the bottom of the library; W70 12 with the same card and the top.
- W74 10 with *Tuvok, Chief Tactical Officer*. *Burakos, Party Leader* shows the fault without a target: the first defending player loses the life.
- W74 12 with *Likeness Looter*.
- W70 17 with a battle that is attacked, and also when the attacking creature has left before the planeswalker phases out. After the combat phase the same game is right.

## What was tried and is right

- Abilities that count how often they resolved, when they are copied (*Omnath, Locus of Creation, Ashling the Pilgrim, Rumor Gatherer*).
- Protection and hexproof that are handed on (*Cairn Wanderer, Majestic Myriarch, Eater of Virtue* and others); copies of bestowed Auras; explore with two *Topography Trackers*.
- Rad counters with *Strong, the Brutish Thespian* and *Platinum Emperion*; Roles of one and of two players, their copies, and two that are created at once; *Isamaru, Hound of Konda* renamed by *Witness Protection* beside another one.
- 1,000 random games on two packs: one difference, which comes from an optional payment.
