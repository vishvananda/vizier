# Ninety-fifth wave of host B (W95)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Eight surveys without new cases.

Each survey played one theme that follows an earlier find: "this way" after a replaced event, choices that were never made, readers of an ability that was lost and came back, "as though" against restrictions, repeated processes and rounds of choices, counters that another card changed, objects that meet themselves, and a game that changes while a spell is paid. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Containment Priest exiles the Ornithopter that Oviya puts onto the battlefield, and the card in exile gets no counters | 614.6, 608.2c | it has two +1/+1 counters in exile | without the Priest |
| 02 | Containment Priest exiles the Bears that Rise from the Grave would return, and the card in exile is a green Bear | 614.6, 400.7 | it is a black Zombie | Grafdigger's Cage |
| 03 | Grizzly Bears lost all abilities to Turn to Frog and then got flying from Jump, Sephara, Sky's Blade makes them indestructible, and Murder does nothing | 613.8a, 613.8b, 613.1f | the Bears are destroyed | without Turn to Frog |
| 04 | Duplicant has exiled Hill Giant and becomes a copy of Phyrexian Ingester, which has exiled nothing, so it is a 3/3 | 607.2a, 607.5 | it is a 6/6 | Fiend Hunter |
| 05 | Primal Surge puts Voice of All onto the battlefield, and A chooses a color | 614.12a, 608.2c | **the game cannot go on**: each answer is refused, and the view stops with `IncompleteKnowledge` | Grizzly Bears |
| 06 | B accepts the offer of Tempt with Reflections and chooses a color for the own token of Voice of All | 614.12a, 608.2c | **the game cannot go on**, in the same way | Grizzly Bears |
| 07 | Magister of Worth returns Voice of All after a vote for grace, and A chooses a color | 614.12a, 608.2c | **the game cannot go on**, in the same way | Grizzly Bears |
| 08 | Another Round with X = 0 exiles Voice of All and returns it, and A chooses a color | 614.12a, 608.2c | **the engine stops**: `invalid_in_flight_cursor` | Grizzly Bears |
| 09 | Three Forests pay for Grizzly Bears, and Haruspex keeps its five +1/+1 counters | 118.3c, 601.2g | two counters are gone, and no Forest is tapped | Llanowar Elves |
| 10 | Under Opalescence, Journey to Nowhere exiles itself, comes back and then exiles Grizzly Bears | 607.2a, 603.6c, 603.10a | **the engine stops**: `event_apply` | it exiles the Bears at once |
| 11 | Under Opalescence, Parallax Wave exiles Grizzly Bears and then itself, and both cards come back | 607.2a, 603.6c, 603.10a | the Wave stays in exile | only the Bears are exiled |
| 12 | Nightfall Predator fights itself and deals damage to itself equal to twice its power | 701.14c | no damage | it fights Craw Wurm |
| 13 | The reconfigure ability of Lizard Blades cannot target Lizard Blades | 702.151a | it is allowed, and the cost is paid for nothing | it targets Grizzly Bears |
| 14 | Bonecrusher Giant becomes the target of Shock and is sacrificed for mana in the payment, and its ability still deals 2 damage | 601.2c, 603.2, 601.2g | the ability never triggers | another creature is sacrificed |
| 15 | Grizzly Bears are sacrificed for mana while Murderous Cut is cast, and delve then exiles them | 601.2g, 601.2h, 702.66a | the Bears are refused for delve | the Bears were in the graveyard before |

**Please take 05 to 08 and 10 first**, because these games cannot go on. Then 14, 11, 04, 03, 09, 15, 12, 13, and last 01 and 02, which change only a card in exile. 08 to 10 of W91 (*Swords to Plowshares, Crib Swap*) and the umbra armor files of W93 (04, 05, 07) still come before all of these.

## The width of the faults

- **05 to 08 are one family with W55 02, W58 04 to 09, W58 13, W82 02 and W94 10: a permanent that a spell or ability puts onto the battlefield asks something as it enters, and the game cannot take the answer.** 05: also with *Watery Grave*; in a survey also *Clone, Vesuva, Pithing Needle, Pacifism* and *Cavern of Souls*, and the same with *Fishing Gear, Aid from the Cowl* and *Reason // Believe*. 06: only the token of the opponent has the fault, the tokens of A ask rightly. 07: in a survey also *Clone, Phyrexian Metamorph* and *Adaptive Automaton*. 08: in a survey also with X = 1 and 2, *Clone* and *Adaptive Automaton*. Right in the same survey: *Show and Tell, Genesis Wave, Elvish Piper, Living Death, Rise of the Dark Realms, Cloudshift*. A map of the whole family by the form of the text runs now and comes with W96. One repair for all of them would be better than one for each card.
- **01 and 02: an effect that puts a card onto the battlefield and changes it also changes the card when it goes to exile instead.** 01: in a survey also *Memnite, Walking Ballista* and *Mistcaller*. 02: in a survey also *Abuelo's Awakening, Liliana, Death's Majesty, Portal to Phyrexia* and six more.
- **03: whether one effect depends on another is decided without the ability that was lost.** Also *Serra Angel*, *Kenrith's Transformation* with *Flight*, and *Kwende, Pride of Femeref* with *Lance* (no double strike). In a survey also *Frondland Felidar* and *Jubilant Skybonder*, and with *Lignify, Snakeform, Humble, Sudden Spoiling, Ovinize* and *Frogify*. Right: *Jump* before *Turn to Frog*, and *Sephara* as the last one; in a survey effects that change only power and toughness (*Favorable Winds*).
- **04: cards that one card has exiled count for the card that it becomes.** Also *Angel of Serenity*: when the copy dies, the *Giant* goes to the hand of its owner. In a survey also *Hoarding Dragon, Spell Queller, Bane Alley Broker, Realm Razer, Worldgorger Dragon* and more, and *Phyrexian Ingester* and *Angel of Serenity* as the first card. *Fiend Hunter* does not have the fault as the first card, and in a survey *Banisher Priest* neither.
- **09: the automatic payment takes a mana ability that removes counters although the lands are enough.** *Craw Wurm* with six Forests costs all five counters of *Haruspex*, and *Subterranean Hangar* loses all its counters. In a survey also *Fountain of Cho, Mage-Ring Network, Saprazzan Cove, Dwarven Hold, Rushwood Grove, Hollow Trees* and two of the *Mana Batteries*. Right: *Workhorse* and small spells. No rule says how the game chooses, as with 12 and 13 of W85, but the player loses something that nobody chose to spend.
- **10 and 11: a permanent that exiles itself with its own ability.** 10: also *Petravark* beside *Ashaya, Soul of the Wild* and *Leonin Relic-Warder* beside *Mycosynth Lattice*; in a survey *Icy Prison*. In a survey *Touch the Spirit Realm*, which has only one ability for both, is right. *Oblivion Ring* rightly refuses itself.
- **12:** also a token copy of *Hivespine Wolverine* that fights itself.
- **13:** also *Rabbit Battery*, and in a survey thirteen more cards with reconfigure. The rulings of both cards (2022-02-18) say "another target creature". Other abilities with "another target" are right.
- **14: "becomes the target" is looked at only when the spell has been cast.** The source can go as an additional cost (*Fling* that sacrifices its own target) or as the cost of an ability (*Goblin Bombardment*). It also fails when the source is not the target: *Horobi, Death's Wail* is sacrificed, and the target of *Shock* stays. In a survey also *Cephalid Illusionist, Goldspan Dragon, Mouse Trapper, Emberheart Challenger, Nadu, Winged Wisdom* and *Livewire Lash*. Triggers of tapping and dying in a payment are right in the survey.
- **15: the cards for a graveyard cost are fixed before the mana abilities.** In a survey also *Tombstalker*, escape (*Uro, Titan of Nature's Wrath*), collect evidence (*Extract a Confession*), "exile a creature card from your graveyard" (*Stitched Drake, Makeshift Mauler*) and *Grim Lavamancer* with *Lotus Petal*.

## Known faults that are wider

- **W77 18, a choice made for the old card is used by the new card (607.5).** This is a large family. *Adaptive Automaton* with the type Bear becomes *Plague Engineer*, and the Bears of the opponent are 1/1 (own). In a survey the same with colors (*Voice of All* to *Diamond Mare*), names (*Phyrexian Revoker* to *Meddling Mage* and back), players (*True-Name Nemesis* to *Stuffy Doll*), odd and even, and the words of the *Sieges*. It has the same root as 04.
- **W94 07, a copy without a choice:** also *Call to Arms*. *Mirage Mirror* becomes a copy of it and is sacrificed (own). In a survey also with *Mirrorform*, and *Lurebound Scarecrow* that was manifested and is turned face up. In the same survey about 160 other cards with "as this enters, choose" are right as a copy without a choice.
- **W79 13, "you may put it onto the battlefield; if you don't":** *Risen Reef* finds *Dryad Arbor* beside *Grafdigger's Cage*, and after "yes" the card stays in the library and does not go to the hand (own). *Kukemssa Pirates* with *Guardian Beast*: after "yes" the damage is missing (own). In a survey also *Kenessos, Priest of Thassa, Parcelbeast, Skyclave Invader* and *Rulik Mons, Warren Chief*.
- In surveys: W58 04, *Risen Reef* also with *Vesuva, Cavern of Souls* and *Unclaimed Territory*; W94 04, a creature with shadow and *Aether Web* must block when *Lure* asks for it; W85 13, *Lotus Bloom*; W93 03, also after *Power Conduit* took the counter; W69 13, W79 02 and W84 15 with new cards.

## Played, and right

"As though" and permissions against restrictions (about 750 games: shadow, landwalk, defender, flash, haste, hexproof, mana of any color), counters that other cards add, move or remove (about 300 games), and the total cost of a spell when the source of a reduction or a tax leaves in the payment.

## Not decided

- ***Armor of Thorns* and similar cards beside *Vedalken Orrery*.** Cast in combat, the engine sacrifices it at the cleanup step. Its text and 307.5a look only at the moment of the cast. The ruling (2022-12-08) says that it is not sacrificed when another effect gave the permission. There is no file.
- ***Realm Razer* beside *Ashaya, Soul of the Wild*** exiles itself with all lands, and its last ability does not trigger. It must trigger (603.10a), but then the game is an endless loop. There is no file.
- **A permanent that becomes a copy of a card with its own name** (*Voice of All* of *Voice of All*) keeps its choice. 607.5 can be read against it.
