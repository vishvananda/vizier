# Seventy-second wave of host B (W72)

28 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B57`. An attack without new cases.

First the new base was checked. All 484 fault files of W34 to W71 ran on it on both boundaries: **210 are right, 272 are open, 2 are accepted limits, and none that passed before fails now.** The list is in the plan. The 76 cases that are only on this branch pass.

Then the next 120 cards were attacked ruling by ruling, and the rules were read again for places that no case touches: the source of an ability whose card is no longer there, how a spell is judged while it is cast, changed targets, abilities that an object can't have, and special mana symbols. Each reported fault was checked again with other scripts and other cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Torbran adds 2 to the damage of the channel ability of Twinshot Sniper, a red card in the graveyard | 108.4a, 609.7c, 614.1a | `engine fault: program_evaluation` | Shock |
| 02 | Niv-Mizzet, Visionary draws two cards for the 2 damage of the same ability | 108.4a, 603.2, 120.7 | nothing triggers | Shock |
| 03 | The same ability deals 2 damage to Belltower Sphinx of B, and A mills two cards | 108.4a, 120.7, 608.2h | `engine fault: program_evaluation` | Shock |
| 04 | Brown Ouphe counters the same ability, whose source is an artifact card | 113.7, 115.1, 602.1 | refused: `no_legal_targets` | Aeolipile, which is sacrificed |
| 05 | Damage that cannot be prevented does not trigger Phyrexian Vindicator | 615.12, 615.13, 603.2 | it triggers | Stormwild Capridor |
| 06 | Pendrell Flux lets the player pay {2}{W/P} for Porcelain Legionnaire with two Islands and 2 life | 107.4f, 118.13b, 118.12a | nobody is asked, the Legionnaire is sacrificed | with a Plains |
| 07 | Ice, the blue half of Fire // Ice, taps Silver Knight, which has protection from red | 709.3b, 702.16b, 601.2c | refused: `no_legal_targets` | White Knight |
| 08 | Swift End, an instant on Murderous Rider, destroys Beloved Chaplain, which has protection from creatures | 715.3b, 702.16b, 601.2c | refused: `no_legal_targets` | Murder |
| 09 | Nyxborn Rollicker is cast with bestow on Beloved Chaplain | 702.103b, 702.16b, 601.2c | refused: `no_legal_targets` | Savannah Lions |
| 10 | Steel Golem does not stop its controller from casting Nyxborn Rollicker with bestow, as an Aura spell | 702.103d, 601.3 | refused: `cast_timing_restriction` | without the Golem |
| 11 | Feroz's Ban does not make Nyxborn Rollicker cost more when it is cast with bestow | 702.103d, 702.103b, 601.2f | refused: `cannot_pay` | without the Ban |
| 12 | Valley Floodcaller lets its controller cast Nyxborn Rollicker with bestow in response to a spell | 702.103d, 601.3b | refused: `sorcery_timing` | in the main phase |
| 13 | The new controller of Epic Confrontation changes its first target and leaves the second one, which is illegal now, unchanged | 115.7d, 608.2b | refused: `chosen target is not eligible` | both targets change |
| 14 | Craw Wurm does not have the trample of Massive Might, because Archetype of Aggression was there when it resolved, even after the Archetype is destroyed | 113.11, 611.2c, 702.19b | the Wurm has trample again | the Archetype is destroyed first |
| 15 | Blast-Furnace Hellkite costs only {R}{R} after Reaper King is sacrificed for artifact offering, because each {2/W} symbol can count as {2} | 118.7e, 702.48a, 107.4e | refused: `cannot_pay`; with nine mana the game stops: `ability_definition` | Pith Driller |
| 16 | A player exiles Fire // Ice, which is red and blue in the hand, as the blue card for Force of Will | 709.4, 709.4b, 118.9 | not offered | Unsummon |
| 17 | Karador, Ghost Chieftain costs {3} less to cast from the command zone with three creature cards in the graveyard | 903.8, 601.2f, 113.6 | refused: `cannot_pay`, the full price is asked | the same card in the hand |
| 18 | The player whose turn it is concedes in the upkeep, and Howling Mine lets nobody draw in that turn | 800.4j, 800.4i, 504.1 | the next player draws the card; the player view stops: `Graph(IncompleteKnowledge)` | nobody leaves |
| 19 | Sundial of the Infinite exiles a commander spell, its owner puts it into the command zone, and the turn is over | 724.1c, 724.1f, 903.9a | the turn goes on in the cleanup step, and its player gets priority | an ordinary spell |
| 20 | Far // Away is cast fused: Hill Giant returns to the hand, and then B chooses which creature to sacrifice | 702.102d, 701.21a | player view only, stops: `Graph(IncompleteKnowledge)` | Away alone |
| 21 | The attacking Wind Drake is a land when the ability of Shadow Puppeteers resolves, and it does not become a Dragon | 205.3d, 205.1b | a land with the subtype Dragon | it is a Frog creature |
| 22 | Serra Paragon lets its controller cast Nyxborn Rollicker with bestow from the graveyard | 702.103a, 702.103d, 601.2b | bestow is not offered | Lurrus of the Dream-Den |

**Please take 17 and 18 first.** Both happen in ordinary games with several players: 17 makes 37 commanders too expensive, and 18 needs only a *Howling Mine* and a player who concedes. Then 01 to 04 with one cause, 16, 07 to 09 with one cause, and 10 to 12 with one cause.

## How wide each fault is

**17: a commander with a written "This spell costs {N} less to cast" pays the full price from the command zone.** Tried: *Karador, Ghost Chieftain; Hamza, Guardian of Arashin; Licia, Sanguine Tribune; Ghalta the Immovable; Ghalta the Unstoppable; The Lord of the Eagles; Cyan, Vengeful Samurai; Emrakul, the Promised End; Octavia, Living Thesis; The Dawning Archaic; Yuma, Proud Protector; Gwaihir the Windlord; Traxos, Academy Guardian*, and "affinity for artifact creatures" of *Urza, Chief Artificer*. 37 legendary creatures in the five packs have such a text. From the hand, the graveyard, the library and exile the same cards are right. From the command zone these work: affinity for artifacts, Equipment, creatures and Birds (*Krang, Emry, Imskir, Nahiri, Bartz and Boko*), delve (*Tasigur*), convoke (*Kasla, Winter*), improvise (*Ironheart*), dash (*Ragavan, Zurgo*), kicker (*Verix, Tourach*), multikicker (*Batroc*), the other cost of *Zahid*, and reductions by another permanent.

**18: "that player" in a trigger at the beginning of a step, after the player whose turn it is has left.** The next player in turn order takes the place: they draw for *Howling Mine* and *Font of Mythos*, take the damage of *Charging Cinderhorn*, and sacrifice for *Keldon Twilight*. A ruling of *Charging Cinderhorn* names this case. The player view stops as soon as such a trigger is on the stack, also for *Wound Reflection*, which does not say "that player". 27 cards in the packs have such a trigger for the draw step or the end step. If the player leaves while the trigger is already on the stack, or if another player leaves, the game is right.

**01 to 04: a card that is discarded or exiled from the hand or the graveyard for its own ability has no controller.** 01: also *Mechanized Warfare, Twinflame Tyrant, Tomik, Izzet Sparkmage, Soul-Scar Mage, The Mindskinner* and *Fiery Emancipation*, also when the opponent has it, and with *Trumpeting Carnosaur, Resounding Thunder, Soul of Shandalar* and *Jiwari, the Earth Aflame*. *Furnace of Rath, Gratuitous Violence, Luminesce* and *Circle of Protection: Red* are right. 02: also *Night Dealings, Talon of Pain, The Red Terror, Tamanoa, Retaliator Griffin, Farsight Mask, Chandra's Pyreling, Auntie Blyte, Bad Influence* and *Virtue of Courage*. 03: also *Phyrexian Obliterator, Reaper of Sheoldred, Crag Saurian, Deflecting Palm, New Way Forward* and *Honorable Passage*. 04: also *Ouphe Vandals* and *Ayesha Tanaka*; *Green Slime* and *Tawnos, Urza's Apprentice* are right.

**16: a split card has only the color of its left half in the hand, the graveyard, the library and exile.** Seen on five split cards. *Kaervek, the Punisher* cannot target *Cut // Ribbons* as a black card, *Sickening Shoal* does not take it, and *Lotuslight Dancers* does not find it. The mana value, both names (*Cabal Therapy*), one half on the stack and a fused spell on the stack are right.

**07 to 09: the targets of a spell are checked against the whole card, not against the part that is cast.** This is wrong in both directions: Ice may be cast on a creature with protection from blue, and it does nothing when it resolves. The same is true for "hexproof from red", for "can't be the target of red spells", and for the name that *Runed Halo* chose. Also *Turn // Burn, Wax // Wane, Lanterns' Lift* (disturb on *Lantern Bearer*), and casts with *Omniscience* and *Sram's Expertise*. New targets by *Redirect* or for a copy are right, and so are all abilities, also when their source has changed its color.

**10 to 12: a spell that is cast with bestow counts as a creature spell while it is cast.** Bans: *Steel Golem* and *Aether Storm* stop it, *Nullhide Ferox* does not. Costs: *Feroz's Ban, Planar Gate* and *Krallenhorde Howler* apply, *Thalia, Guardian of Thraben* and *Hero of Iroas* do not. Flash: *Prophet of Kruphix* and *Vivien, Champion of the Wilds* give it, *Valley Floodcaller* does not. *Dazzling Theater* gives it convoke. A ruling of *Prophet of Kruphix* names this case. Triggers on a cast are right. Split halves, Adventures, prototype, disturb and face-down spells are right in all of this.

**22:** also *Muldrotha, the Gravetide*, which has a ruling that names bestow, and a permission for only some spells on top of the library. Dash, kicker and multikicker are offered.

**13: each copy, too.** *Twincast, Reverberate* and *Fork* on *Epic Confrontation* of an opponent; *Deflecting Swat* when one target of Fire has died. The division of damage and the modes stay as they were, and that is right.

**14:** also an effect on all creatures of the player, and also when the Archetype loses its abilities. A trample counter and *Rancor* apply again after the Archetype has gone, and that is right.

**06:** also *Pith Driller* and *Slash Panther*, and *Reaper King* with ten Islands: the {2} half of {2/W} is never offered. {C}, {S} and hybrid symbols of two colors are right. Phyrexian symbols are right in a cast, for flashback (*Past in Flames*), replicate (*Djinn Illuminatus*), encore (*Wire Surgeons*) and offering. *Essence Leak* and *Disruption Aura* have the same words.

**19:** also *Time Stop*, and also when the owner leaves the card in exile. **20:** whoever owns the returned creature and whoever chooses. With only one creature left nobody is asked, and the game is right. **21:** an artifact creature that becomes a Zombie keeps that subtype when it is no creature any more. **15:** the only card with such symbols that is an artifact.

## What shows nothing new

- **120 cards ruling by ruling:** about 550 scripts, seven faults.
- **A source "you control" against any source, doubled in the landed games of one pack:** 1,700 games. The only two stops are file 01.
- **X in harmonize, flashback, kicker, suspend and in delayed triggers; emblems as sources; sources that left, were stolen or sacrificed; ability bans and taxes for cards in the hand and the graveyard; counters that cannot be placed, as a cost, a move or damage with wither; the names of halves and back faces:** all right.

## Known faults in a new form

- **W70 14** (two reductions of hybrid symbols): also *Bard Class* and *Samut, Tyrant Smasher*.
- **W68 02 and W67 06** (copies of a spell that is not an ordinary card): also with *Thurid, Mare of Destiny*.
- **W58 09** (a token copy that asks what to devour): also with *Abyssal Harvester*.
- **W71 21** (a spell that another player takes over): also a spell that exiled a card from the hand (*Force of Will*) or revealed one.

## Not decided

- *Manascape Refractor*: an ability of a basic land type cannot be activated by hand with `producing`. The automatic payment works, so this is perhaps only the script form.
