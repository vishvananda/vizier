# Ninety-second wave of host B (W92)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Seven surveys without new cases.

The surveys played uncommon rulings from January 2013 to March 2018 in six lists (about 1,000 rulings played), and once more the steps inside one resolution (over 300 games). Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Flame Rift beside Furnace of Rath and Dictate of the Twin Gods: A orders the two effects, and then B | 616.1, 101.4 | player view only, **stops** when B is asked: `IncompleteKnowledge` | one of the two enchantments |
| 02 | Ritual of the Returned exiles Lhurgoyf, and the Zombie is 2/3, as the card was in the graveyard | 608.2h | it is 1/2, as the card is in exile | Craw Wurm |
| 03 | For Burning of Xinye B may not choose the indestructible Darksteel Citadel | 608.2d, 702.12b | accepted, and one Forest stays | four Forests |
| 04 | For the copy of Ghostly Flicker that Howl of the Horde makes, a list with only one new target is refused | 707.10c, 115.7d | **the game stops**: `program_evaluation` | a list with both targets |

**Please take 04 first (the game stops), then 01 (the player view stops), 02 and 03.** 08 to 10 of W91 (*Swords to Plowshares, Crib Swap*) still come before all of these.

## How wide each fault is

- **01:** also on the turn of B, with one enchantment for each player, *Earthquake*, and *Pyroclasm* with one creature for each player. In a survey also in combat, and with *Gisela, Blade of Goldnight*. Right: only one player is asked, also twice (*Pyroclasm* with two creatures of B, *Lightning Bolt*). W62 04 is another cause: there the view stops at the first question of a modal spell.
- **02:** also *Lobelia Sackville-Baggins* (one Treasure and not two), *Scour the Desert* (two Birds and not three) and *Venom, Deadly Devourer* (two counters and not three). In a survey also with *Mortivore* and *Tarmogoyf*. The rulings of *Ritual of the Returned* (2014-04-26) and *Lobelia* (2023-06-16) say it.
  - Right: *Morbid Bloom, Rotfeaster Maggot, Flesh // Blood, Soul Separator, Dread Defiler*, and *Lie in Wait*, which returns the card to the hand.
  - Right for 14 cards that move a creature from the battlefield and read its power or toughness, with *Scion of the Wild*, which counts itself: *Swords to Plowshares, Phthisis, Sever Soul, Devour in Shadow, Grisly Spectacle, Fling, Diamond Valley* and others.
- **03:** in a survey also the caster, who chooses first. The ruling of *Burning of Xinye* (2013-07-01) says it. No other landed card has these words. *Remorseless Punishment* refuses each choice that is not possible.
- **04:** each copy that an ability makes: also *Dualcaster Mage, Naru Meha, Master Wizard, Lithoform Engine, Thousand-Year Storm, Double Vision* and *Mirari*, and also *Forked Bolt*. In a survey also *Swarm Intelligence* and *Wort, the Raidmother*, with *Rolling Thunder* and *Fiery Justice*. Right: *Twincast, Fork, Redirect, Deflecting Swat* and a free cast with *Sram's Expertise* refuse the same answer; an empty list keeps the targets.

## Known faults with new cards

- W67 11 and W82 19, one permanent chosen for each target: *Zada, Hedron Grinder* with *Common Bond* and *Mirrorwing Dragon* with *Seeds of Strength* make no copy (own); *Radiate* finds no legal target, also with *Agony Warp* (survey).
- W77 02: nobody is asked when *Obstinate Baloth* is discarded beside *Leyline of the Void* (own); *Loxodon Smiter* (survey).
- W58 05: *Emeria Shepherd* puts *Holy Strength* onto the battlefield, and each of two hosts is refused (own). With only one host, and with *Sun Titan*, it is right.
- W79 11: *Snake of the Golden Grove* beside *Solemnity* (survey). W81 02: *Goblin Dark-Dwellers* casts *Capsize* without buyback (survey). W82 06: *Alhammarret's Archive* with *Tainted Remedy* (survey).
- W73 03, a shuffle that nobody sees: also when the creature has toughness 0. *Progenitus* under *Toxic Deluge* with X = 10 goes into the library, and *Psychic Surgery* of B does not trigger (own); *Darksteel Colossus* (survey). *Damnation* is right.

## What is right

- **The steps inside one resolution** (survey): what a step brings onto the battlefield counts for the next step (*Mondrak, Academy Manufactor, Soul Warden, Platinum Emperion, Vorinclex, Winding Constrictor*); changes of control before and after "untap"; lost abilities, counters, transformations, phasing; the same target in two modes; no state-based actions between two steps; each player in turn, with three players. The fault W91 08 to 10 is only about what a step takes away.
- **Rulings** (surveys): all other games were right.
- **Escalate, spree and tiered costs** (own): *Final Showdown* takes the abilities first, so *Darksteel Myr* dies and *Blood Artist* does not trigger; *Lively Dirge* returns the card that it has just found; *Getaway Glamer* looks at the greatest power after the exile; *Requisition Raid* beside *Rest in Peace*; *Shifting Grift* exchanges two artifact creatures twice.

## Not decided

- *As Foretold* casts *Crater's Claws*, and an announced X = 2 is taken as 0 (this may be the test runner).
