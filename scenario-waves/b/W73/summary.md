# Seventy-third wave of host B (W73)

28 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B58`. An attack without new cases.

The next 120 cards were attacked ruling by ruling. Then rules without a case were tried: the keyword actions of 701 and 702, paying life while an effect resolves, melded cards, merged creatures that are face down, turns and phases that are skipped, and prevented damage. Each reported fault was checked again with other scripts and other cards. One report was wrong and is left out.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Evil Presence makes a Forest a Swamp while its controller has Umbra Mystic | 613.1f, 305.7, 702.89a | **the engine process ends** (`unexpected EOF`) | without the Mystic |
| 02 | Grizzly Bears was stronger than Old Man of the Sea for a moment before his ability resolved, and stays with its controller | 611.2b | the Old Man takes it | nothing changes the power |
| 03 | Cosi's Trickster sees that an opponent shuffles Progenitus into their library because of the legend rule | 704.5j, 614.6, 701.24a, 603.2 | nothing triggers | Progenitus is sacrificed to Diabolic Edict |
| 04 | Grafdigger's Cage leaves Hill Giant on top of the library when Soul Summons would manifest it | 701.40f, 614.17 | the Giant enters face down | a Forest is on top |
| 05 | Rooftop Storm lets its controller cast the Zombie commander Grimgrin, Corpse-Born from the command zone for {0} | 118.9, 903.8, 601.2b | the other cost is not offered | the same card in the hand |
| 06 | Divination is cast for collected evidence with Conspiracy Unraveler by a player without mana | 118.9, 701.59a, 601.2b | player view only: the cast is not offered | with {U}{U}{U}, which stays |
| 07 | Colossal Clone Master enters as a copy of Terravore and is 3/3 for three lands with different names | 707.9d, 604.3 | it is 5/5, for the lands in the graveyards | a copy of Craw Wurm |
| 08 | The controller of Platinum Emperion cannot pay 2 life as Phyrexian Processor enters | 119.8, 614.12a | the game stops: `invalid_in_flight_variables` | they pay 0 |
| 09 | A player with Platinum Emperion cannot pay 3 life for Plague of Vermin | 119.8, 608.2d | accepted: the life stays, and the Rats come | without the Emperion, more life than the player has |
| 10 | Oblation shuffles both cards of Hanweir, the Writhing Township into an empty library, and their owner draws both | 712.21, 712.21c, 701.24a | `engine fault: event_apply` | Hanweir Garrison alone |
| 11 | Cubwarden mutates on top of a manifested Hill Giant, the creature is face up, and two Cats are created | 730.2e, 730.2a, 702.140c | it stays a face-down 2/2 creature without a trigger; the player view stops: `Graph(IncompleteKnowledge)` | a face-up Hill Giant |
| 12 | Ixidron turns a merged creature face down | 730.2f, 708.2 | player view only, stops: `Graph(IncompleteKnowledge)` | a creature that is not merged |

**Please take 01 first,** because the process dies and not only the game. Then 05, which every Commander deck with such a permanent meets, and 08 with 09.

## How wide each fault is

**01: an Aura that takes abilities away, beside "Auras attached to permanents you control have umbra armor".** Also *Lignify, Imprisoned in the Moon, Darksteel Mutation* and *Song of the Dryads*, on any creature or land, whoever controls it, and also when the Mystic comes after the Aura. *Rancor, Control Magic, Crab Umbra, Turn to Frog* and *Humility* are right beside the Mystic. *Lignify* is right beside *Greater Auramancy, Fountain Watch, Aura Flux, Archon of the Wild Rose, Sterling Grove, Knight Exemplar*, *Rashel, Fist of Torm*, *Ekthi, Contaminator Priest* and *Callaphe, Beloved of the Sea*. Probably the grant to the Auras and the Aura that takes abilities away wait for each other without end.

**02:** a ruling of the card names it. If he is untapped and tapped again before the ability resolves, the game is right. A change of power after the ability has resolved ends the effect, and that is right. Abilities "for as long as you control" of *Merieke Ri Berit, Olivia Voldaren, Rubinia Soulsinger* and *Dragonlord Silumgar* are right when the control was lost for a moment.

**03: only when a state-based action puts the card into the graveyard.** Also *Darksteel Colossus* with toughness 0. A sacrifice by an effect or as a cost, a card that is milled and a spell that is countered are right, and so are the trigger of *Serra Avatar* and a search in an empty library.

**04:** also cloak. A ruling of the Cage names manifest. Beside the Cage these are right: *Zombify, Reanimate* (the life is lost), *Animate Dead*, persist, and *Clone* and *Phyrexian Metamorph* from the graveyard. *Worms of the Earth* is right with *Rampant Growth*, and with *Zombify* on *Dryad Arbor*.

**05: another cost that a permanent offers for spells.** Also *Fist of Suns*, *Jodah, Archmage Eternal*, *Leyline of Mutation*, *Nissa, Worldsoul Speaker* and *Conspiracy Unraveler*. From the hand and from the top of the library all of them are right. The graveyard is W66 24, which is the same fault with *Gravecrawler* as well. Convoke, emerge (*Herigast, Erupting Nullkite*) and delve (*Teval, Arbiter of Virtue*) that a permanent gives are right from the hand, the command zone, the graveyard and the library.

**06:** also a creature spell. The view offers the cast only if the printed cost could be paid as well. A spell that costs {0} is offered. *Nissa, Worldsoul Speaker*, *Rooftop Storm* and *Leyline of Mutation* are offered without the printed cost.

**07:** also a copy of *Pack Rat*. *Quicksilver Gargantuan, Dollhouse of Horrors* and *Croaking Counterpart*, which set numbers, are right with such creatures.

**08 and 09: "pay any amount of life".** 08: also *Nameless Race* and *Minion of the Wastes*. "You may pay 2 life" and "unless you pay 2 life" are not offered beside the Emperion, and that is right.

**10:** also *Proteus Staff*, and every way to the bottom of the library. For merged creatures it is W70 09. The hand, the graveyard, exile and a return from exile are right, and so are the mana value, a token copy with mana value 0, a meld with a token (both are exiled) and a meld with a card that another player owns.

**11 and 12: a merged creature that is face down.** The view also stops when Cubwarden goes under the face-down creature, and for a morph effect on *Sea-Dasher Octopus* over or under the Bears.

## What shows nothing new

- **120 cards ruling by ruling:** six of the twelve faults.
- **Grafdigger's Cage, Worms of the Earth and a ban on permanent cards from graveyards beside the landed games of one pack:** 5,500 games. Only cards that go through exile or the stack still move, and that is right.
- **Printed colors, types, supertypes, mana value and power of every card in the graveyard and in the hand, all five packs:** only split cards (W72 16) and three waterbend sorceries (W57 04) are wrong.
- **Every legendary creature cast from the command zone against the hand:** 2,300 games, only W64 11 to 13 and W72 17.
- **Nineteen card layouts manifested, then stolen, phased out, copied, returned, blinked and destroyed:** all right.
- **Phasing until *Oubliette* leaves, *Ixidron* with a double-faced creature, skipped turns with extra turns, *Moment of Silence*, *Primitive Etchings* with dredge, *Sindbad* with a replaced draw, reveals that find no nonland card, prevention with *Vigor, Phyrexian Hydra, Phytohydra* and *Acolyte's Reward*:** all right.

## Known faults in a new form

- **W69 04, W69 05** (a merged creature that dies triggers twice): also a melded creature.
- **W65 02** (a merged commander that returns to the hand): also *Brisela, Voice of Nightmares* with the commander *Gisela, the Broken Blade*.
- **W70 12** (the order of two cards on top of the library): also a melded creature.
- **W69 09** (life lost by a player who has left): also *Cryptborn Horror*, whose ruling names it, and *Tainted Sigil*.
- **W37 04** (a resolving spell casts a card with kicker): *Reinterpret* and *Mnemonic Deluge* do not offer *Fight with Fire* at all.
- **W35 13** (an Aura that takes abilities away from a land creature): also *One with the Stars* on *Dryad Arbor*, which still taps for {G}.

## Not decided

- *Mind Spring* cast with `variable x = 2` for collected evidence (*Conspiracy Unraveler*) is accepted, and X is 0 then. The number should be refused (107.3b).
