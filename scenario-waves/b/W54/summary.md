# Fifty-fourth wave of host B (W54)

27 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

The landed cases let a card do its work once, in the usual way. This wave lets the same thing happen in another way: a creature enters by a cast, as a token copy, as a *Clone*, from the graveyard or after a flicker; it dies by damage, by destruction or by -2/-2; an ability triggers twice or is copied. The result must be the same. It also plays random games with real cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | After Last Chance has resolved, A casts Shock in the same main phase | 500.7, 603.7a | player view only, stops: `IncompleteKnowledge` at the payment | the same with Time Warp |
| 02 | A player leaves while an ability of Kav Landseeker waits for the next turn of that player, and B casts Shock | 800.4a, 603.7a | player view only, stops: `IncompleteKnowledge` at the payment | nobody leaves |
| 03 | The caster of Path to Exile leaves while B is asked whether to search | 800.4a, 104.3a | player view only, stops: `IncompleteKnowledge` | B answers first |
| 04 | A token copy of Fertilid beside Humility is a 1/1 without counters | 614.12, 707.2 | wrong result: it enters with its two counters | Fertilid cast beside Humility |
| 05 | A token copy of Dread Wanderer beside Humility enters untapped | 614.12, 707.2 | wrong result: it enters tapped | Dread Wanderer cast beside Humility |
| 06 | A Clone beside Rhythm of the Wild copies Grizzly Bears and enters with the counter of riot | 614.12a, 707.5, 702.136a | stops: `invalid_in_flight_choices`, also when A copies nothing | Grizzly Bears cast beside Rhythm of the Wild |
| 07 | Plague Engineer beside Rhythm of the Wild enters with the counter of riot and with a creature type | 614.12a, 702.136a | player view only, stops: `IncompleteKnowledge` | the Engineer without Rhythm of the Wild |
| 08 | Primal Clay beside Rhythm of the Wild becomes a 3/3 and enters with the counter of riot | 614.12a, 702.136a | stops: `invalid_in_flight_choices` | Primal Clay without Rhythm of the Wild |
| 09 | Copy Enchantment enters as a copy of The Elder Dragon War with three lore counters | 707.5, 702.155b | stops: `program_evaluation` | a copy of History of Benalia; the Saga itself |
| 10 | Vesuva enters as a copy of the Sheltered Valley of the same player, which is sacrificed | 707.5, 616.2 | stops: `event_apply` | a copy of the Sheltered Valley of the opponent |

01 to 03 were sent as a note on the same day.

## How wide each fault is

**1 and 2. An ability that waits for a later turn.** Each of the 690 cards that speak of a later turn was played once, and a *Shock* followed. Only *Last Chance*, *Final Fortune*, *Warrior's Oath* and *Chance for Glory* stop the view: the loss at the end step of the turn that they add. 2 is the same stop with another cause; the turn for which the ability waits never comes, because its player has left.

**3. The player who asks leaves.** About 30 cards ask an opponent something as they resolve and fail in this way, among them *Settle the Wreckage*, *Covenant of Minds*, *Dire Downdraft*, *Uncharted Voyage*, *Imperial Edict*, *Monomania* and *Goblin War Cry*. The native boundary is right.

**4 and 5. Token copies beside *Humility*.** *Cackling Counterpart* and *Rite of Replication* copied each creature that enters with counters or tapped. 179 token copies keep the counters and 50 enter tapped. The same creatures are right if they are cast, returned with *Zombify* or exiled and returned with *Cloudshift*. The summary of W52 said that "enters with counters" is right beside *Humility*; that holds for these three ways only.

**6 to 8. Two questions as one creature enters.** This is the family of W53 10, and here the second question comes from another card. *Rhythm of the Wild* was put beside the 778 creatures that have a text about entering:

| Way | What stops |
|---|---|
| *Clone* | 563 creatures, that is each one that could be copied (nearly all of the others die as 0/0 before) |
| cast | 53 creatures that ask for a type, a color, a name, a player or a card: the view of a player (7). *Primal Clay*, *Primal Plasma*, *Corrupted Shapeshifter*, *Minion of the Wastes*, *Nameless Race*: both boundaries (8) |
| returned from the graveyard | 36 creatures with devour, amplify and the like: the view of a player |
| flickered | 27 of these |

*Uncivil Unrest*, the other card that gives riot, does the same with *Clone*. Without *Rhythm of the Wild* the 778 creatures show only the faults of W53. Four hundred and forty-three cards that change how something enters stood beside a plain creature in six ways of entering; riot is the only fault there, and the other differences are in the text of the card ("nontoken", "wasn't cast").

**9 and 10. Copies of enchantments, artifacts and lands.** All 549 artifacts, enchantments and lands with a text about entering were cast or played, copied, returned and flickered (*Copy Enchantment*, *Sculpting Steel*, *Vesuva*; *Replenish*, *Argivian Restoration*, *Splendid Reclamation*; *Flicker of Fate*, *Ghostly Flicker*), and once more without the flicker beside *Blood Moon*. All nine Sagas with read ahead stop as a copy of *Copy Enchantment*; *Mirrormade* and *Estrid's Invocation* do the same, and a token copy (*Mythos of Illuna*) is right. *Vesuva* stops only if the land that it copies leaves the battlefield by the copy's own replacement effect. *Cursed Mirror* copied by *Sculpting Steel*, *Mirrormade* or *Phyrexian Metamorph* stops when it copies a creature in turn (`invalid_in_flight_choices`), which belongs to W53 10.

## What shows nothing new

- *Grizzly Bears* destroyed, burned or with -2/-2 beside each card that looks at a creature that dies: all differences come from the power or toughness that the card reads, or from the choice at a sacrifice.
- A trigger doubled by *Panharmonicon* and the same trigger copied with *Strionic Resonator* (about 2,250 cards in three packs): the same results, apart from chance and the second event that a copy does not see. *Panharmonicon* also doubles an ability that "triggers only once each turn" (*MACH-1, Swooping Scoundrel*). I found no rule or ruling that settles this, so there is no file. One answer that no player may give stops the engine where it should be refused: one new target for the copy of an ability with two targets (*Petradon*, `program_evaluation`); with two targets, or none to keep the old ones, it is right.
- A *Shock* after one landed case of each card, in two packs: the view goes on.
- About 2,000 random games (`mix.py`): only fault 1.
- The surveys of W52 and W53 on the new packs, as far as they are finished: the unused *Words of Worship* in all five packs, a card face down, phased out or in another zone, and *Dress Down* in the first pack. All differences are explained by the text of the card or by the layers.

## New tools

`ways.py` compares one event in several ways, and `mix.py` plays the random games. Both are in the kit.

The cards are in the corpus already, so nothing is promoted by this wave.
