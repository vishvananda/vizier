# Eighty-eighth wave of host B (W88)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Nine surveys without new cases, the old fault files on the current base, and the rest of the sweep that puts each landed permanent into a short turn.

The surveys played: cards cast from exile or owned by another player; additional costs and cost changes against all ways to cast; what the game remembers about how a spell was cast; loyalty, emblems, delayed and reflexive triggers; single cards that many people play; spells cast while another spell resolves (two times); and the neighbours of faults that have been repaired (two parts). Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | The game goes on when A has exiled Willbender of B with Hedonist's Trove and has three Islands | 702.37c, 601.3 | player view only, **stops**: `offer.ability_source` | Grizzly Bears |
| 02 | Cascade of Bloodbraid Elf casts Dawn's Truce, and A promises the gift to B | 702.85a, 702.174a, 608.2g | **the game locks**: `illegal_target_decision` for each answer; the player view stops | Divination |
| 03 | Sram's Expertise lets A cast Into the Flood Maw without a gift, with a target | 608.2g, 601.2c, 702.174a | refused: `target_context_changed` | Unsummon |
| 04 | Sram's Expertise lets A cast Jilt without kicker, with a target | 608.2g, 702.33a | player view of B only, **stops**: `IncompleteKnowledge` | Cyclonic Rift |
| 05 | Future Sight lets A cast Willbender face down, and three Islands pay | 702.37c, 601.2g | player view only: the automatic payment **stops**: `InvalidObservation` | from the hand |
| 06 | A leaves when A's own Fact or Fiction asks for an opponent, B gets priority, and the Shock of B resolves | 800.4a, 800.4j | C has priority (`no_priority`), and the next spell **stops** the game: `event_apply` | Opt |
| 07 | Cackling Counterpart makes a token copy of Scaleguard Sentinels without a counter | 707.2, 614.1c | **stops**: `program_evaluation` | Grizzly Bears |
| 08 | A casts Pox with one creature, and B chooses one of two creatures | 701.21a, 101.4 | player view of B only, **stops**: `decision.object_group.options` | A chooses too |
| 09 | C leaves while Rhystic Study asks B for {1}, B does not pay, and A draws | 800.4a, 104.3a | player view of B only, **stops**: `decision.continuation` | C leaves earlier |
| 10 | Cascade of Bloodbraid Elf casts Slagstorm for 3 damage to each player | 702.85a, 700.2a, 608.2g | refused: `invalid_in_flight_cast` | Boros Charm with a target |
| 11 | Sram's Expertise lets A cast Barbed Lightning, and A pays {2} for entwine | 118.9d, 702.42a, 608.2g | refused: `cannot_pay`; the player view of B stops | cascade |
| 12 | Cascade of Bloodbraid Elf casts Behind the Mask, and A collects evidence | 702.85a, 118.8, 701.59a | nobody is asked | Sram's Expertise |
| 13 | Cascade of Bloodbraid Elf casts Lava Spike, and A splices Glacial Ray onto it | 702.47a, 601.2b, 608.2g | refused: "choice actor is not the decision authority"; the player view of B stops | from the hand |
| 14 | Chandra, Torch of Defiance exiles Boros Charm, A pays for it, and it deals 4 damage to B | 608.2g, 601.2c, 700.2a | refused: `cannot_pay`; in the player view the automatic payment stops | Lightning Strike |
| 15 | Heightened Awareness, which Flickerwisp has exiled, comes back at the end step, and A discards the hand | 614.1c, 614.12a, 603.7a | A keeps the hand | Replenish |
| 16 | Oblivion Ring leaves, Living Lore comes back, and A exiles Divination for it | 614.1c, 614.12a, 607.2a | nobody is asked, and Living Lore dies as a 0/0 | Reanimate |
| 17 | A casts Flame Jab from the graveyard with Festival of Embers and keeps the Swamp in hand | 702.81a, 601.2b, 118.8 | refused: `cannot_pay` | no land in hand |

**Please take 10, 02 and 14 first, then 15, 16, 07 and 06, then 11, 03 and 08.** 10, 02 and 14 happen in ordinary games with *Bloodbraid Elf* and *Chandra*, and in 10 the player is left with a question that no answer satisfies. 15 and 16 give a wrong result without a message.

## A spell that is cast while another spell or ability resolves: 02 to 04, 10 to 14

There are two groups of ways into such a cast, and they fail in different places. **Cascade and discover** pay additional costs correctly, but lose the gift, a mode without a target, optional evidence and a splice with a target. **All other ways** (*Sram's Expertise, Electrodominance, Etali, Villainous Wealth, Torrential Gearhulk* and others) judge the card as if its mana cost had to be paid.

- **02:** also *Scrapshooter*, and *Geological Appraiser* (discover). In a survey also *Shardless Agent, Valley Rally, Wear Down* and *Into the Flood Maw*. "Cancel" is refused too. Right: *Dawn's Truce* through *Sram's Expertise, Electrodominance* and *Etali*. The refusal comes from the gift branch of `resume_player_choice` in `player_choice.rs`.
- **03:** also with *Electrodominance* and with the gift promised; in a survey also *Blooming Blast, Crumb and Get It* and *Wear Down*. Right: with *Omniscience, Kess* and from the hand.
- **04:** also *Tear Asunder*. *Jilt* is offered only when {1}{U} is in the pool: that is W70 06, and W70 11 for sorceries. *Barbed Lightning* with one mode stops the view of B in the same way.
- **10:** also *Golgari Charm, Izzet Charm* (draw two cards), *Boros Charm* (indestructible), *Atarka's Command*, the first tier of *Fire Magic*; with *Maelstrom Colossus* also *Cryptic Command* (tap, draw) and *Austere Command*; with *Geological Appraiser* also *Slagstorm* and *Boros Charm*. Right: *Pyroclasm, Abrade, Cryptic Command* with bounce, and *Boros Charm* through *Sram's Expertise*.
- **11:** *Thunder Magic* is not offered without a land, although its first tier costs {0}. In a survey also *Ice Magic, Unfortunate Accident, Blessed Alliance, Collective Brutality, Grab the Reins*, and 13 other ways.
- **12:** in a survey also *Extract a Confession, Vitu-Ghazi Inspector* and *Analyze the Pollen*.
- **13:** in a survey also *Kodama's Might*, and the host *Reach Through Mists*. A splice without a new target is right.
- **14:** the player has to pay, and the chosen mode has a target. Also *Abrade*, also with floating mana and with a payment by hand; in a survey also *Izzet Charm, Selesnya Charm* and *Kolaghan's Command*, and the ways *Chandra, Acolyte of Flame* and *Toshiro Umezawa*. In the same survey also free casts as soon as *Thalia, Guardian of Thraben* adds {1} (*Djinn of Wishes, Sunbird's Invocation, Sram's Expertise*). Right: *Boros Charm* in the mode without a target, *Lightning Strike*, and *Boros Charm* cast later with *Light Up the Stage*. "Cancel" leads back to the card (survey). So 10 fails for modes without a target and 14 for modes with one.
- **Right** (survey): kicker with the same targets, multikicker, buyback, strive, mandatory costs, X = 0, division, Auras, Adventures, split cards, the tax of *Thalia*, a free cast inside a free cast, madness and miracle.
- **Right** (second survey): suspend, *Wild Evocation*, hideaway with *Collector's Cage*, *Djinn of Wishes, Aetherworks Marvel, Sunbird's Invocation, Rashmi, Mind's Dilation, Oracle of Bones, Maelstrom Wanderer, Spelltwine*, both faces of modal double-faced cards, and the copied triggers of these ways.
- **Not known:** bargain, casualty, conspire, replicate, squad and offspring. The test runner pays by itself in such a cast and leaves the next line only for kicker and buyback (`hands_over` in `execute.rs`), so no case can show them. A small change there would open six keywords.

## What repairs have left: 01, 05 to 09 and 15 to 17

We ran our 740 older fault files on this base. 180 of the 621 that fit into one pack pass now. Then we played neighbours of about 115 of them; most repairs hold.

- **01** is left of W41 02. *Lidless Gaze* and *Outrageous Robbery* are right; the cards that say "exiled with this" are not: *Hedonist's Trove* and *Nightveil Specter*. Also with megamorph and disguise. It needs three mana sources, and nobody has to cast anything.
- **05** is left of W43 04. With floating mana it is right. Also with disguise (*Dog Walker*).
- **06** is left of W53 01. Also when B has been chosen for the piles, and *Syphon Mind*; in a survey also *Fleshbag Marauder, Lash Out, Minds Aglow* and *Show and Tell*. Right: *Opt*, and a player who leaves before or after the resolution; in a survey *Reprocess* and *Preordain*.
- **07** is left of W38 06, whose row names the card. In a survey also *Quasiduplicate* and *Rite of Replication*. Right: *Clone*; in a survey *Cloudshift* and *Zombify*.
- **08** is new and needs no concession. In a survey also with lands and with three players. Right: A has no creature or is asked too; in a survey *Smallpox, Death Cloud, Barter in Blood* and *Innocent Blood*.
- **09** is left of W51 08. In a survey also *Mystic Remora*. Right: C leaves before the cast or after the answer of B; in a survey *Esper Sentinel*.
- **15 and 16** are neighbours of W50 02 and W41 18. The permanent comes back by a delayed trigger or by a "leaves" trigger. "Discard", "exile a card" and "sacrifice any number" are then skipped. Also *Shimatsu the Bloodcloaked, Gorger Wurm* and *Gluttonous Slime* with *Flickerwisp*, and *Heightened Awareness* with *Oblivion Ring*; in a survey also *Wood Elemental, Turn to Mist, Otherworldly Journey* and *Banisher Priest*. Right: a color (*Voice of All*), a card name (*Meddling Mage*), life (*Phyrexian Processor, Steam Vents*) and a copy (*Clone, Copy Enchantment*) are asked.
- **17** is left of W41 09, which passes with an empty hand. Also *Raven's Crime*, and *Kess, Dissident Mage*; in a survey *Throes of Chaos*. With a land that is discarded the cast is accepted.

## What is right

- **What a spell and a permanent remember** (survey, about 45 kinds of readers): counterspells and triggers with a quality against all ways to cast; kicked, bargained, "cast from your hand", mana spent, converge, sunburst; copies on the stack. We added gift with *Double Major* and an evoked *Mulldrifter* taken with *Aethersnatch*.
- **Cost changes** (survey): 22 forms of a spell against 32 reductions and taxes, with exact mana and one less. Only bestow is wrong (W72 11, W86 12).
- **Loyalty, emblems, delayed and reflexive triggers** (survey, about 25 kinds).
- **Single cards that many people play** (survey, about 70 games).
- ***Suspend, foretell* and *plot*** against eleven restrictions and grants of flash.
- **The end of a permission to play a card:** "until the end of your next turn", "until your next end step", "until your next turn" and "this turn", at the last moment and one moment later, also with an extra turn, a skipped turn and in the turn of the other player.
- **A permission after its source** has left, was blinked, was stolen or has lost its abilities (*Nightveil Specter, Theater of Horrors, Ragavan, Hostage Taker*).

**The sweep:** every second landed permanent stands in a short turn. The change of turn is finished (10,957 cards), with nothing new after W87 17. The turn of the other player and the removal in response are still running (about 4,000 cards), so far without a new fault.

## Known faults with new cards

- **W71 09 and W75 05: the two additional draws of *Sylvan Library* are never replaced or forbidden.** Also beside *Notion Thief* and *Hullbreacher* (A draws both cards) and *Narset, Parter of Veils* (A may choose to draw). These cards are played in many Commander decks; please take it earlier.
- W70 06 and 11: also *Etali, Primal Storm*; in a survey *Etali, Primal Conqueror, Villainous Wealth* and *Mosswort Bridge*.
- W67 10: *Double Major* on a mutating *Sea-Dasher Octopus*. W67 14 and 15, W37 16: *Double Major* on a creature cast with dash, blitz or warp (survey).
- W37 06: the emblem of *Jaya Ballard* with *Remand* and *Memory Lapse* (survey).
- W51 15 and 16: a concession is refused during *Spelltithe Enforcer, Impulse, Demonic Tutor, Balance, Primal Clay, Meddling Mage, Voice of All, Clone* and others (survey).
- W63 03: *Ancestral Vision* through permissions that let a player pay (survey). W83 10: a phased-out creature with dash or warp (survey). W85 19: *Suntouched Myr* (survey). W57 04: *Spirit Water Revival* (survey).
- W86 12: *High Seas, Heartless Summoning* and *Feroz's Ban* read a bestowed spell as a creature (survey).
- W52 05 to 07: also with *Dress Down* (*Metallic Mimic, Voice of All, Bloodspore Thrinax*).
- W66 18: *Underworld Breach* also with *Brazen Borrower, Lovestruck Beast, Order of Midnight* and *Foulmire Knight* (survey). W66 26 and 27: *Festival of Embers* and *Kess* also with *Cling to Dust, Radical Idea* and *Wild Ride* (survey).
- W86 03: *Cackling Counterpart* also on *Ulvenwald Abomination* and *Sinuous Predator* (survey). W82 13: *Fires of Invention* also with *Fire // Ice* and *Dusk // Dawn* (survey). W58 10: *Animate Dead* and *Dance of the Dead* with *Living Lore* (survey). W38 05 and W82 02: *Cloudshift* with *Living Lore* and *Shimatsu* (survey).

## Two notes on the test runner

- With a free cast (*Omniscience, Fires of Invention, As Foretold*) the runner drops the line `variable x = 3` without an error. The engine correctly uses X = 0, but a case for 107.3b that expects a refusal cannot be written, and one that expects X = 0 passes with any number.
- `choosing { … }` with an unknown name (`variable kicker`) is ignored without an error, so the spell is cast without kicker.
