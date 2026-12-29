# Ninety-third wave of host B (W93)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Seven surveys without new cases.

The surveys played uncommon rulings from before 2013 in six lists, and the rulings of 125 cards that the earlier lists had left out (about 1,200 rulings and variations of them). Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Hellfire beside Rest in Peace: both creatures are exiled, none has died, and A is dealt 3 damage | 700.4, 614.6 | 5 damage | without Rest in Peace |
| 02 | Coretapper has put the charge counter on Jeweled Amulet, whose mana ability makes no mana | 106.5 | **the game stops**: `program_evaluation` | Ice Cauldron |
| 03 | A casts Shock with a Mountain beside the same Jeweled Amulet | 106.5, 601.2g | player view only, **stops**: `InconsistentFact` | the Amulet has no counter |
| 04 | Eland Umbra saves Grizzly Bears from Vendetta, and A loses 2 life, the toughness without the Umbra | 608.2h, 702.89a | 6 life | no Umbra |
| 05 | Hyena Umbra saves Grizzly Bears from Noxious Gearhulk, no creature is destroyed, and A gains no life | 702.89a, 614.6 | 3 life | no Umbra |
| 06 | Enduring Renewal replaces the draw of Fa'adiyah Seer with another draw, and A keeps Shock | 121.6c | Shock is discarded | no Enduring Renewal |
| 07 | Eland Umbra saves the only creature from March of Souls, and nobody gets a Spirit | 702.89a, 109.2 | a Spirit for the controller of the Umbra | no Umbra |
| 08 | Kenrith's Transformation enchants an animated Mutavault, which is still a 3/3 Elk creature in the next turn | 205.1a, 611.3a | the Aura goes to the graveyard, Mutavault is a land | the same turn |
| 09 | Mantle of the Ancients chooses Wild Growth, which cannot enchant Grizzly Bears and stays in the graveyard | 303.4i, 303.4g | **the game stops**: `zone_change` | Rancor |

**Please take 04, 05 and 07 together (umbra armor), then 08 and 09, then 02 with 03, and then 01 and 06.** 08 to 10 of W91 (*Swords to Plowshares, Crib Swap*) still come before all of these.

## Umbra armor: 04, 05 and 07

Umbra armor replaces the destruction: the creature is not destroyed, and the Umbra is destroyed instead. The rest of the spell must see the creature as it is now (608.2h), and must not count it, or the Umbra, as a destroyed creature.

- **04, the old toughness or power:** also *Sever Soul* and *Phthisis*, and *Vendetta* after *Giant Growth* (9 life and not 5). In a survey also *Devour in Shadow, Orzhov Charm, Vraska's Stoneglare, Chastise* and *Broken Visage*, with *Boar Umbra* and *Hyena Umbra*. The ruling of *Vendetta* (2010-06-15) is this game.
- **05, "if a creature is destroyed this way", "if that creature dies this way":** also *Kaervek's Purge* (B loses 2 life) and *Kalitas, Bloodchief of Ghet* (a Vampire appears). Right with regeneration, a shield counter, an indestructible creature and *Rest in Peace*.
- **07, "for each creature destroyed this way, its controller":** also *The Curse of Fenric* (a Mutant for the controller of the Umbra).
- **Right with an Umbra:** *Descent of the Dragons, Fumigate, Overwhelming Forces, Smashing Success, Mogg Infestation, Hellfire, Demonic Junker, Cinder Cloud, Blood Money, Kaya's Wrath, Deadly Tempest, Rain of Daggers* and *Rampage of the Clans*.

## The other faults

- **01:** also *Mogg Infestation* (four Goblins and not none), and with *Leyline of the Void*. In a survey with a finality counter. The ruling of *Hellfire* (2009-10-01) says it. Right: *Kaervek's Purge*; in a survey *Cinder Cloud* and *Kalitas*. Right, because the words are "destroyed", "sacrificed" or "exiled this way": *Fumigate, Decree of Pain, Descent of the Dragons, Bane of Progress, Ob Nixilis, the Ascended, Reprocess, From the Ashes, Vicious Betrayal* and *Crypt Incursion*.
- **02 and 03:** also with mana from the pool, and with a counter in the start state. In a survey with *Surge Node*, after *Steady Progress*, and when the Amulet was charged by itself, left and came back. The ruling of *Jeweled Amulet* (2008-10-01) names this case. Right: a spell of the other player, attacks, *Mirage Mirror* as *Coldsteel Heart, Quirion Elves* or *Thriving Isle*, and *Chrome Mox* and *Pit of Offerings* without a card.
- **06:** also *Sindbad*, and with *Zur's Weirding*. The rulings of both creatures name *Enduring Renewal*. In a survey *Thought Reflection, Alhammarret's Archive* and *Abundance* are right.
- **08:** also *Witness Protection, Reprobation, Amphibian Downpour* and *Trickster's Elk*; also on a crewed *Aradara Express*, on *Mind Stone* when *March of the Machines* leaves, and on a Forest with *Living Terrain*. In a survey also *Frogify* and *Darksteel Mutation*. The ruling of *Kenrith's Transformation* (2019-10-04) says it. Right: *Oko, Thief of Crowns, One with the Stars* and *Imprisoned in the Moon*; *Lignify* falls off, because its text does not say "creature".
- **09:** in a survey also *Animate Artifact, Consecrate Land*, and *Rancor* on *Mirran Crusader*, and each Aura when the creature has died, or was returned or exiled before the ability resolves. Right there: an Equipment, one legal and one illegal Aura together, and no target.

## Known faults with new cards

- **W72 01, a card without a controller deals damage, and the game stops:** *Guardian Seraph* with the channel ability of *Twinshot Sniper* (own); in a survey eleven more, for example *Angrath's Marauders, City on Fire, Embermaw Hellion* and *Solphim, Mayhem Dominus*, also with the cycled *Solar Blast, Gempalm Incinerator* and *Slice and Dice*.
- **W72 02, "whenever a source deals damage" stays silent for the same sources:** *Night Dealings, Tamanoa* and *Michiko Konda, Truth Seeker* (own); all three are right with *Shock*.
- W77 11, a state that is true only for a moment: the graveyard for *Immortal Coil* is empty while the own prevented *Lightning Bolt* resolves, and A must lose (own). With a *Lightning Bolt* of B it is right.
- In surveys: W74 08, *Kjeldoran Home Guard* also when it has blocked; W79 03, *Splinter Twin* with *Doubling Season*; W86 19, *Blaze* on *Mistmeadow Skulk*.

## What is right

- **Rulings** (surveys): all other games were right, for example *Journey to Nowhere* and *Icy Prison* that have left before their first ability resolves, *Protean Hydra* with *Doubling Season*, *Steady Progress* without a counter, *Nyxathid* after *Donate*, and *Chimeric Mass* without counters.
