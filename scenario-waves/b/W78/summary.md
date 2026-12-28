# Seventy-eighth wave of host B (W78)

28 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. An attack without new cases.

The next 120 cards, those with exactly three rulings of their own, were attacked ruling by ruling: more than 600 short games. Beside them two questions were surveyed with many cards: is a player asked in the same way when a spell, an ability, a trigger or combat causes an event, and what follows after "you may" and "if you do" when the action is impossible. Each reported fault was checked again with other scripts and other cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Ob Nixilis destroys Craw Wurm with two Umbras, and A chooses which Umbra is destroyed instead | 616.1, 702.89a | **the game stops**: `decision_routing` | Murder |
| 02 | Qasali Pridemage destroys Legacy Weapon beside Rest in Peace, and A shuffles it into the library | 616.1, 614.6 | nobody is asked, the Weapon is exiled | Disenchant |
| 03 | Thought Gorger can get no counter beside Solemnity, so A does not discard the hand | 608.2c, 101.3 | A discards the hand | without Solemnity |
| 04 | A has drawn a card, and beside Spirit of the Labyrinth Jeskai Elder offers no other draw | 121.3, 608.2d | A may choose the draw, draws nothing and discards a card | without the Spirit |
| 05 | Two creatures attack B, one of them is destroyed, and Mangara still draws a card | 608.2h, 603.4 | no card | both attackers stay |
| 06 | Parallel Lives doubles the token of Warchief Giant, and one of the two attacks C and the other one Jace Beleren | 702.116a, 508.4 | A is asked once, and both tokens attack the same | one token |
| 07 | Archangel Elspeth made Gideon an Angel, and he is an Angel again when he becomes a creature on the next turn | 205.1b, 613.8 | Gideon, Ally of Zendikar is no Angel | Gideon, Martial Paragon |

**Please take 01 first,** because the game cannot go on, and it needs only a creature with two Umbras, or with one Umbra and a shield counter or a regeneration.

## How wide each fault is

**01 and 02: an ability that destroys something cannot ask which replacement effect applies.** 01 stops with every pair of umbra armor, a shield counter and a regeneration, and with activated abilities (*Visara the Dreadful*), loyalty abilities, triggers (*Big Game Hunter*), *Nevinyrral's Disk* and *Pernicious Deed*. *Oblivion Stone* asks. Spells ask rightly (*Murder*, and *Wrath of God* also for two creatures with two Umbras each), and so does damage, also deathtouch in combat. Two regenerations need no question. 02 is the silent form: when the choice is about the zone, the ability decides for the exile. *Ob Nixilis* beside *Kalitas, Traitor of Ghet* and *Rest in Peace* does the same, where *Murder* asks. W77 02 is close: there the card is discarded, sacrificed or milled.

**03: "put a counter. If you do" goes on when no counter can be put.** Also *Noyan Dar, Roil Shaper* and *Wall of Resurgence*: the land gets no counters, becomes a 0/0 creature and dies. A ruling of *Solemnity* says that a player cannot choose to put the counters. *Aven Mimeomancer* and *Sphinx-Bone Wand* are right in the same place. Costs with counters are refused rightly (*Devoted Druid, Wall of Roots, Barrenton Medic*).

**04:** the same for "Draw a card. If you do" in the text of a helper card. W75 05 is *Sylvan Library*, which really draws the cards. The file has no line for the answer: with only one possible answer nobody needs to be asked.

**05:** also *Unsummon*. When *Act of Aggression* takes the attacker, no card is drawn, and that is right. A ruling of *Mangara* names both.

**06:** also with *Doubling Season*, and also *Broodbirth Viper* and *Auton Soldier*. A ruling of *Auton Soldier* names it. *Hanweir Garrison*, which makes two tokens by itself, asks two times.

**07:** only this Gideon. *Gideon, Champion of Justice, Gideon, the Oathsworn* and lands that become creatures again keep the type. A ruling of *Archangel Elspeth* names it.

## Known faults that were met again

- W77 13 and 15 also for proliferate: beside *Hardened Scales* and *Corpsejack Menace* a creature with one counter gets four more, and nobody is asked.
- W70 08 with *Klothys, God of Destiny* beside *Urabrask the Hidden* and *False Floor*. A ruling names it.
- W72 21 with *Archangel Elspeth*: Gideon is still an Angel when he is no creature.
- W71 05 with *Villainous Wealth* and *Burn at the Stake*. W74 06 with *Ygra, Eater of All* and *Turn to Frog*.
- W77 02 with *Wilt-Leaf Liege* beside *Leyline of the Void*.

## Checked and right

- Two effects for one draw (*Alhammarret's Archive* and *Notion Thief*, dredge) and for counters (*Hardened Scales* and *Corpsejack Menace*) ask for spells, abilities, triggers and combat.
- Life totals that cannot change, or cannot become higher (*Leyline of Punishment, Platinum Emperion*): *Soul Conduit, Tree of Redemption, Tree of Perdition, Blessed Wind, Beacon of Immortality, Magister Sphinx* and *Repay in Kind*.
- *Blossombind* with costs that untap: *Pili-Pala, Merrow Wavebreakers, Knacksaw Clique* and *Devoted Druid*.
- The other rulings that were played showed nothing. Those that were not played are mostly about deck building, Two-Headed Giant and random choices.

## Doubtful

- The automatic payment of the player view sacrifices *Grizzly Bears* to *Ashnod's Altar* or *Phyrexian Altar* for *Sol Ring* or *Shock*, and nobody chose it. The native boundary answers `cannot_pay`. Both use *Lotus Petal* and *Simian Spirit Guide* without a question. Should an automatic payment sacrifice a creature?
- *Cori-Steel Cutter* has left the battlefield, and A is still asked whether to attach it. The answer changes nothing.
