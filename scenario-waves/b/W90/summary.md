# Ninetieth wave of host B (W90)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Ten surveys without new cases.

The surveys played: actions in which the game asks several questions; newer keywords and older keywords that no survey had reached; uncommon rulings since June 2023 in four lists (about 490 rulings played); who does what an effect says; the modes of triggered abilities; and the steps of casting a spell. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Each player draws for Temple Bell, and both dredge | 702.52a, 121.2, 101.4 | **stops**: `illegal_object_decision` for each answer of B | Prosperity |
| 02 | Exalted Dragon attacks past Propaganda, and A sacrifices a land and pays {2} | 508.1h to 508.1j | player view only, **stops**: `IncompleteKnowledge` | no Propaganda |
| 03 | A casts the copy of Egon that Shiko makes as Throne of Death | 712.11b, 707.12, 712.8f | the token is Egon | the front face |
| 04 | A casts the copy of Bonecrusher Giant that Shiko makes as Stomp, and B counters it with Negate | 715.3b, 707.12 | Negate is refused: the spell is a creature spell | the card itself |
| 05 | B pays the tribute of Pharagax Giant with Vorinclex of B, and the Giant gets four counters | 702.104a, 122.6a, 614.1a | one counter | no Vorinclex |
| 06 | Each player puts a doom counter for Eye of Doom, and Vorinclex of B doubles only the one of B | 122.6, 614.1a | no counter at all | no Vorinclex |
| 07 | Pyroclasm deals 2 damage to each of two Palisade Giants of B, and each keeps its own damage | 614.5, 616.1f, 616.2 | one Giant takes 4 | one Giant |
| 08 | A discards four cards at once with Monument to Endurance, and each mode is chosen only once | 603.3c, 700.2b | the fourth trigger takes the first mode again | three cards |
| 09 | Mystic Retrieval is cast from the graveyard, and it cannot return itself | 601.2a, 601.2c, 115.5 | accepted | another card |
| 10 | A casts Defeat with two other cards in hand on Maro, which then has power 2 | 601.2a, 601.2c | refused | one other card in hand |
| 11 | A cannot cast Ghalta, Primal Hunger for eight mana beside Psychosis Crawler and three other cards in hand | 601.2a, 601.2f | accepted | nine mana |
| 12 | A chooses no mode for Biblioplex Tomekeeper, the ability is removed, and A plays a land | 603.3c, 700.2b | refused: `land_timing`, the ability stays on the stack | Downwind Ambusher without a target |
| 13 | Bloodbraid Elf cascades into Mind Spring, X is 0, and A draws no card | 107.3b, 702.85a | **stops**: `program_evaluation` | Lava Spike |
| 14 | Double Major copies Spider-Man, Web-Slinger, which was cast for its web-slinging cost | 707.10, 702.188a | **stops**: `event_apply` | the mana cost |
| 15 | Zurgo Bellstriker is cast for its dash cost beside Humility, has no haste and cannot attack | 702.109a, 613.8a | accepted | no Humility |

**Please take 13 and 08 first, then 03 with 04, 12 and 09 (with 10 and 11), then 05 with 06, 01 and 14.**

## A spell is announced while its card still counts in the old zone: 09 to 11

The card moves to the stack first (601.2a). Then come the targets, the division and the cost. The engine does these steps with the card still in the hand or in the graveyard. We think that this is one cause.

- **09:** also *Cling to Dust* with escape, *Purify the Grave, Coffin Purge, Turn the Earth, Recoup, Memory's Journey, Dryad's Revival* and the aftermath half of *Never // Return*; in a survey *Call to Mind* with *Past in Flames* and with *Yawgmoth's Will*. The spell then has an illegal target and does nothing. Right: a card in the hand, and *Bonebind Orator* ("another target").
- **10:** the other direction too: *Smite the Monstrous* is accepted on a *Maro* that has power 3 after the move, and does nothing. *Monstrous Onslaught* asks for a division of 3 where 2 is right. In a survey also *Last Breath*.
- **11:** in a survey also *The Skullspore Nexus, The Great Henge, Ghalta the Unstoppable, Molten Monstrosity*, and *Lhurgoyf* or *Mortivore* as the card leaves a graveyard.
- **Right:** delirium (*Drag to the Roots* with *Past in Flames*), and reductions that count cards in the own graveyard (survey). An ability may target the card that it exiles as its cost (*Soul of Innistrad, Gravestone Strider*), and it does.

## A copy of a card that is cast: 03 and 04

"Copy it. You may cast the copy." The game asks for the face, takes the answer and its cost, and then the spell has the characteristics of the front face.

- **03:** also with *Nashi, Moon's Legacy* and with *Esika* as *The Prismatic Bridge*. With one Swamp and *Nashi* the player pays {B} and gets a 6/6 *Egon*.
- **04:** *Essence Scatter* can counter the copy of *Stomp*, *Beast Whisperer* triggers, *Young Pyromancer* does not. The copy of *Restorative Burst* is an artifact spell, and the copy of *Ice* by *Arcane Proxy* is red and is called *Fire*. The effect of the instant or sorcery is right.
- **Right:** a copy of a spell on the stack (*Twincast* on *Stomp* and *Ice, Lithoform Engine* on *Throne of Death*), and the card itself, cast by *Sram's Expertise*.

## Modes of triggered abilities: 08 and 12

- **08:** *Gala Greeters* with one mode left and the two Goblins of *Dragon Fodder* uses that mode and then the first one again. Also with *Panharmonicon*; in a survey *Genku, Future Shaper, Galadriel, Light of Valinor* and *Lita, Little Orphan Amphibian*. Right: as many triggers as modes, and triggers one after the other.
- **12:** also *Hullbreaker Horror*; in a survey *Ravager Wurm, Ertai Resurrected, Rankle, Master of Pranks, Sawblade Slinger, Dreamshackle Geist, Bumi, King of Three Trials* and four more. *Stifle* could take such an ability. **The code keeps the empty choice on purpose** (`empty_modes_selected` in `triggers.rs`), and three landed cases pass once after `[]`: `ertai-resurrected-none`, `rankle-master-of-pranks-none`, `biblioplex-tomekeeper-declines-preparation`. A repair may have to change them. Right: "choose one" without a legal mode.

## Who puts a counter: 05 and 06

If the text gives this to another player, the engine counts the controller of the source.

- **05:** also *Vorinclex* of A (four counters and not one), *Generous Patron* of B (no card), and *Lae'zel, Vlaakith's Champion* of A (three and not two); in a survey *Ornitharch, Nessian Demolok*, and *Terrasymbiosis* and three more cards that watch.
- **06:** also *Hunted Nightmare* and *Quicksilver Fountain*; in a survey *Alexios, Deimos of Kosmos, Ley Line, Jinxed Choker* and *Tempt with Glory*.
- **Right:** *Battlegrowth* cast by B, *Doubling Season* (it looks at whose permanent it is), and tokens that another player creates (*Wanted Scoundrels, Tempting Contract* with *Parallel Lives*). In a survey all other actions: sacrifice, discard, search, draw, mill, copy.

## The other faults

- **13:** in a survey also *Blaze, Fireball, Banefire, Death Wind, Hurricane* and *Genesis Wave*, and discover with *Geological Appraiser*. Right: *Walking Ballista*, and other free casts (*Sram's Expertise*; survey *Electrodominance, Fight Rigging*).
- **01:** also *Jace Beleren, Mikokoro, Center of the Sea, Otherworld Atlas, Howling Golem* and *Clockwork Fox*, and three players (survey). Only an ability that does nothing before the draw stops. Right: spells, *Geier Reach Sanitarium, Magus of the Wheel*, and one player with dredge. *Library of Leng* or madness for both players is right too.
- **02:** also *Leviathan*; in a survey *Ghostly Prison, Windborn Muse, War Tax* and *Flooded Woodlands*.
- **07:** in a survey also *Earthquake, Anger of the Gods* and two *Ancient Adamantoises*. Beside a *Hill Giant* nobody is asked which Giant takes its damage. Right: one spell at one creature, and two *Protectors of the Crown*.
- **14:** the family of W67 12 (sneak). In a survey also *Spider-UK* and *Spider-Sense* with *Reverberate* or *Lithoform Engine*.
- **15:** also *Dress Down*; in a survey also blitz: *Riveteers Requisitioner* attacks, and its controller draws the card. Right: haste that an effect gives after *Humility* entered (unearth, *Sneak Attack, Goryo's Vengeance*), printed haste, and *Humility* that comes later.

## Known faults with new cards

- **W89 02 and 01, exert and enlist:** the cost need not be mana. *Exalted Dragon* beside *Gust Walker* loses the exert too. Enlist stops also when there is no creature to enlist (survey).
- W66 09: escape with delve also stops *Treasure Cruise* with *Underworld Breach*, if delve pays a part (own).
- W77 02, W78 02: *Rest in Peace* and *Leyline of the Void* beside *Obstinate Baloth, Loxodon Smiter, Dodecapod, Nullhide Ferox* and *Wilt-Leaf Liege*: the card always comes in, and nobody chooses (survey).
- W77 13: *Hardened Scales* with *Vorinclex*. W77 14: *Stridehangar Automaton* with *Anointed Procession*. W79 10: *Wheel of Fortune*. W38 05: *Gorger Wurm* with *Cloudshift* (all surveys).
- W76 10: a face-down cast also with *Assemble the Players, Elven Chorus, Mystic Forge, Bolas's Citadel, Garruk's Horde, Muldrotha, Karador* and *Lurrus* (survey).
- W87 21 and W88 12: *Conspiracy Unraveler* with a card that collects evidence (survey).

## What is right

- **Rulings:** about 460 of the 490 that we played. The rest are the faults above, known faults, and about 15 games that stayed unclear.
- **Newer keywords** (survey): warp, mobilize, plot, craft, casualty, bargain, cloak, manifest dread, freerunning, spectacle, surge, survival, eerie, flurry, behold, firebend, vivid, alliance, corrupted, awaken, outlast, meld, hideaway.
- **Older keywords** (survey): umbra armor, soulbond, extort, exploit, evolve, scavenge, bloodrush, unleash, modular, level up, reconfigure, living weapon, conspire, transmute, clash, devour, vanishing, fading, provoke, rampage, flanking, bushido, fortify, haunt, epic, storm, buyback.
- **Steps of casting** (survey): the cost stays locked as its reducer is sacrificed for mana, a target or a permission that goes while the player pays, the order of cost triggers and cast triggers.
- **Own:** *Nashi, Moon Sage's Scion, Demilich, Kaervek, the Punisher, Panoptic Mirror, Isochron Scepter* and *Arcane Proxy* with additional costs and X.

**The sweep** of every second landed permanent through a short turn: the removal in response is nearly done, the attack of the other player is at 8,000 of 10,957. Nothing new.

## Not decided

- *Lilah, Undefeated Slickshot* beside *Rest in Peace*: nobody is asked which replacement applies.
- Two *Djinn Illuminatus* give only one instance of replicate (W89).
