# Eighty-seventh wave of host B (W87)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Seven more surveys without new cases, and the sweep that puts each landed permanent into a short turn.

The surveys played: the permissions and limits for casting against all ways to cast a card (three times), games with three and four players (two times), cards that change or forbid abilities, and what a permanent is as it enters or leaves the battlefield. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Muldrotha lets A cast Walking Ballista with X = 1 as the artifact spell from the graveyard | 601.2b, 107.3a | **stops**: `unsupported_mana_cost` | Ornithopter as the artifact spell |
| 02 | Teferi, Mage of Zhalfir gives no flash to Fertile Footsteps, a sorcery | 715.3a, 601.3e | **accepted** | refused with Vivien, Champion of the Wilds |
| 03 | Glarb lets A cast Endless One with X = 4 from the top of the library | 202.3e, 601.2b | refused: `not_in_hand` | Future Sight |
| 04 | Glarb lets A cast Finality, whose mana value is 6, from the top of the library | 709.3a, 202.3d | refused; the player view **stops**: `offer.library_source` | Future Sight |
| 05 | B declines the additional vote of Ballot Broker for Capital Punishment | 701.38a, 701.38d | player view only, **stops**: `graph.voting_payoff` | B has no Ballot Broker |
| 06 | Expropriate gives A Brago's Representative first and Grizzly Bears second | 701.38a, 701.38d | player view only, **stops**: `IncompleteKnowledge` | the Representative second |
| 07 | Boon Satyr with bestow enters untapped beside Kismet of B | 702.103b, 614.12 | it enters tapped | Rancor |
| 08 | Soul Warden gives no life when Boon Satyr enters with bestow | 702.103b, 603.6a | A gains 1 life | Rancor |
| 09 | Torpor Orb does not stop Setessan Champion when Boon Satyr enters with bestow | 702.103b, 603.6a | no counter, no card | Rancor |
| 10 | Tanglespan Lookout ("whenever an Aura you control enters") triggers for Boon Satyr with bestow | 702.103b, 603.6a | no card | Rancor |
| 11 | Master Biomancer gives no counters to Boon Satyr, which enters with bestow | 702.103b, 614.12 | two counters | Rancor |
| 12 | A casts Cyclonic Rift with Omniscience and cannot choose overload | 118.9a, 702.96a | **accepted**, for no mana | Rift with one target |
| 13 | A casts Cyclonic Rift for the escape cost of Underworld Breach and cannot choose overload | 118.9a, 702.138a | **accepted** | Rift with one target |
| 14 | A casts an airbent Sea-Dasher Octopus for {2} and cannot choose mutate | 118.9a, 702.140a | **accepted** | the Octopus as a creature |
| 15 | Muldrotha lets A cast Grizzly Bears for its mana cost beside Underworld Breach | 601.2b, 601.3 | refused: `cannot_pay` | Hill Giant in place of the Breach |
| 16 | A casts Stomp from an airbent Bonecrusher Giant for {2} | 715.3, 715.3a | refused: "spell did not offer the declared mode choice" | Bonecrusher Giant |
| 17 | A Sol Ring that has become a copy of Psychic Allergy has no chosen color and deals no damage | 607.2d | **stops**: `program_evaluation` | the Allergy with its color |
| 18 | B declines the additional vote of Ballot Broker for Mob Verdict | 701.38a, 701.38d | refused: "chosen value is not eligible" | B votes twice |
| 19 | A casts Sea-Dasher Octopus with Bolas's Citadel for life and cannot choose mutate | 118.9a, 702.140a | **accepted** | the Octopus as a creature |
| 20 | Lurrus lets A cast Kroxa from the graveyard for its mana cost | 601.2b, 702.138a | refused: `cannot_pay` | Grizzly Bears |
| 21 | A casts Dig Up the Body with Omniscience and sacrifices Hill Giant for casualty | 118.8, 702.153a | refused: "spell did not offer the declared mode choice" | the same for its mana cost, beside Omniscience |
| 22 | A casts Grizzly Bears for two life with Bolas's Citadel beside Future Sight | 601.2b, 118.9 | refused: `cannot_pay` | the Citadel alone |
| 23 | Lurrus lets A cast Lantern Bearer, the front face of a card with disturb, from the graveyard | 712.8a, 601.3 | player view only, refused: `InvalidAction` | Delver of Secrets |

**Please take 12, 13 and 19, then 07 to 11, 15, 20 and 01 first.** They are plays of ordinary Commander games. 12 is strong: *Cyclonic Rift* with overload for no mana.

## Alternative and additional costs: 12 to 14, 19 and 21

- **12:** the same with *As Foretold, Fires of Invention, Fist of Suns* and *Jodah, Archmage Eternal*. The same with overload of *Mizzium Mortars, Vandalblast* and *Damn*, with cleave of *Fierce Retribution* and *Path of Peril*, and with awaken of *Clutch of Currents*. Rulings: *Cyclonic Rift* (2024-01-12), *Fierce Retribution* (2021-11-19), *Omniscience* (2018-07-13).
- **13:** in a survey also *Mizzium Mortars*, *Fierce Retribution*, *Clutch of Currents*, and *Sea-Dasher Octopus* with mutate. Ruling: *Underworld Breach* (2020-01-24).
- **14:** in a survey also *Parcelbeast, Sawtusk Demolisher* and *Dreamtail Heron*. W81 03 is the same for emerge.
- **19:** also *Dreamtail Heron* (survey). Evoke, emerge, dash, blitz, bestow, impending, spectacle and surge are refused with the *Citadel* (survey; we ran evoke).
- **21:** the other direction: an additional cost is legal and is never offered. Also offspring (*Iridescent Vinelasher*). In a survey the same with *Fist of Suns, Jodah, As Foretold, Fires of Invention* and *Conspiracy Unraveler*. Kicker, buyback, entwine, escalate, spree and mandatory costs are right with *Omniscience*, and casualty and offspring are right with the *Citadel* (survey).
- **Right:** *Omniscience* with evoke, emerge, dash, bestow, mutate; cascade, the Expertise cycle, *Electrodominance, Isochron Scepter, Mind's Desire*, and flashback from *Past in Flames* and *Snapcaster Mage* (survey).

## A bestowed Aura as it enters: 07 to 11

W86 09 to 12 show that before the cast the engine reads the creature card. The same happens once more at the moment in which the permanent enters. On the stack the spell is right (*Negate, Essence Scatter, Beast Whisperer, Sram, Monastery Swiftspear*), and later on the battlefield it is an Aura.

- **07:** also *Authority of the Consuls*, which gives a life too, and *Nylea's Emissary*. In a survey also *Blind Obedience, Imposing Sovereign, Thalia, Heretic Cathar, Loxodon Gatekeeper* and *Frozen Aether*.
- **08:** *Flameshadow Conjuring* makes a creature token of the Satyr. In a survey also *Impact Tremors, Guardian Project, Elemental Bond, Warstorm Surge* and others.
- **09:** *Panharmonicon* lets *Setessan Champion* trigger twice. In a survey also *Hushbringer, Doorkeeper Thrull* and *Tocatli Honor Guard*.
- **10:** also *Chishiro, the Shattered Blade* and *Light-Paws, Emperor's Voice*.
- **11:** in a survey also *Grumgully, Metallic Mimic* and *Rhythm of the Wild*.
- **Right:** a Satyr whose target has gone enters as a creature; a copy of the Satyr by *Copy Enchantment* is a creature; a disturbed Aura (survey); and effects of other cards that change what enters: *Opalescence, March of the Machines, Mycosynth Lattice, Enchanted Evening, Ashaya, Maskwood Nexus, Titania's Song, Encroaching Mycosynth, Biotransference*.

## Permissions to cast: 01 to 04, 15, 16, 20, 22 and 23

- **01:** it stops when the game must ask which type or which permission is used. Also *Hangarback Walker*, and *Endless One* with *Lurrus* and *Serra Paragon* together. In a survey also *Stonecoil Serpent, Chamber Sentry*, and *Lurrus* with *Karador*. Right: one permission alone, and *Muldrotha* with *Endless One*. From reading the code: near line 645 of `actions.rs` the question for X is skipped when `offered_cost::cost_of` is set.
- **02:** also *The Prismatic Bridge*, a back face. In a survey also *Heart's Desire, Roost Seek, Charring Bite, Lanterns' Lift*, and *Nyxborn Rollicker* with bestow. *Teferi* gives flash to creature **cards**; before the cast, only the characteristics of the chosen face count.
- **03:** in a survey also *Walking Ballista, Stonecoil Serpent* and *Blaze*. Ruling on *Glarb* (2024-07-26).
- **04:** the player view stops already when A only passes and can pay for the second half. In a survey also *Warrant // Warden, Bottomless Pool // Locker Room* and *Unholy Annex // Ritual Chamber*.
- **15:** also *Kess* and *Gravecrawler*'s own text; in a survey *Lurrus, Karador, Serra Paragon, Emry, Chainer, Gisa and Geralf, Scourge of Nel Toth* and *Past in Flames*. It happens even when the graveyard has no other card for the escape. From reading the code: `cast_method.rs` asks `escape::can_cast` first; retrace already has the way back to another permission.
- **16:** also *Fertile Footsteps*, in a survey *Heart's Desire*. W66 18 is the same for *Underworld Breach*. *Light Up the Stage* is right (survey).
- **20:** the escape of the card itself has the same effect as the *Breach*. Also *Sentinel's Eyes*, and *Muldrotha* with *Kroxa* and *Uro*; in a survey *Underworld Rage-Hound*, also with *Karador*. The graveyard had no other card, so the escape was impossible.
- **22:** nobody is asked which permission is used. With mana the spell costs mana. In a survey also *Garruk's Horde, Glarb, Mystic Forge, Vizier of the Menagerie, Elven Chorus* and *Conspicuous Snoop*.
- **23:** also *Lunarch Veteran*, and *Muldrotha, Karador* and *Serra Paragon*. The disturb cast itself is right.

## Votes and copies: 05, 06, 17 and 18

- **05:** the view stays stopped after the spell has resolved. In a survey also *Tivit, Seller of Secrets* and *Expropriate*. Right: *Plea for Power, Bite of the Black Rose, Tyrant's Choice, Council's Judgment*.
- **06:** it happens when a money vote is still open. In a survey also *Ballot Broker*.
- **17:** the *Allergy* counts "nontoken permanents of the chosen color". 14 other cards with a choice as they enter (*Pithing Needle, Painter's Servant, Voice of All, The Rack* and others) do not stop after *Mirrorform*, and in the sweep no other card stops without its choice.
- **18:** also *Tivit* (survey). *Truth or Consequences* and four other votes accept the refusal. From reading the code: `values()` in `resolution_evaluation_voting.rs` returns the players before it adds the refusal.
- **A player who has left:** the view of that player stops during a vote payoff (*Capital Punishment, Expropriate*). There is no file, because we do not know whether a player who has left still needs a view.

## What is right

- **Cards that change abilities** (survey, about 22 kinds of abilities): *Cursed Totem, Linvala, Damping Matrix, Null Rod, Pithing Needle* and others, costs up and down with exact mana, *Rings of Brighthearth, Illusionist's Bracers*, *Torpor Orb* over 25 cards. No fault. We added borrowed abilities: *Experiment Kraj, Myr Welder, Mairsil, Skill Borrower, Robaran Mercenaries*, also with *Trickbind* and *Interdict*. All right.
- **Leaving the battlefield** (survey): no fault.
- **Three and four players** (survey): combat, monarch, initiative, ring bearer, day and night, taxes, tempting offers, join forces, extra and skipped turns, commander damage, a draw, players who leave. No fault except the votes.
- **Two permissions of the same kind** (survey): two *Lurrus*, two *Kess* and two *Karador* allow exactly two casts. *Iona* and *Archon of Valor's Reach* are right against split cards, Adventures, X, face-down, bestowed and prototype spells. *Gonti, Mnemonic Betrayal, Stolen Goods* and *Dire Fleet Daredevil* are right on the native boundary.
- **Other ways to cast as the permanent enters:** prototype, face down, dash and mutate beside *Elemental Bond, Mentor of the Meek, Welcoming Vampire* and *Soul Warden*.
- ***Mirrorform*** on lands, planeswalkers, Sagas, Classes, double-faced cards, Vehicles, Auras and tokens.

**The sweep:** each landed permanent stands in a short turn. Every second one of them was played in its owner's own turn (10,957 cards) and 8,000 of 10,957 in a change of turn; the form "it is destroyed in response" has begun. It found 17. *Forced Fruition* only looked like a stop: B has lost the game, and the script goes on.

## Known faults with new cards

- W82 13 (*Fires of Invention* reads the whole split card): also Rooms (survey).
- W86 18: *Serra Paragon* accepts *Locker Room* too (survey).
- W86 09: *Winding Canyons*; W86 11: *Calamity's Wake* (survey).
- W72 22: bestow from the graveyard also with *Muldrotha* and *Danitha* (survey).
- W76 10: a card cast face down from another zone also with *Lurrus, Serra Paragon, Garruk's Horde* and *Mystic Forge* (survey).
- W81 01: *Gonti* with *Lightning Berserker* (dash) and *Overlord of the Floodpits* (impending) (survey).
- W81 06 and W85 15: a Room with **both** doors locked (blinked, or a copy) keeps the name of a door, and *Echoing Truth* and *Maelstrom Pulse* take it along with an unlocked one. Its text is right: a locked *Shattered Yard* does not trigger.
- W66 26 (flashback hides *Kess*): jump-start and retrace too. *Radical Idea* with an empty hand cannot be cast at all (survey).
- W72 22: *Muldrotha* does not offer impending (*Overlord of the Balemurk*) either (survey).
- W67 01 and 02: a back face or a prototype through *Gonti, Light Up the Stage* or *Hostage Taker* stops the player view (survey).

## Doubtful, not decided

- An impending permanent (*Overlord of the Hauntwoods*) enters tapped under *Kismet*, and *Rhythm of the Wild* offers riot. Two replacement effects compete, and its controller chooses the order (616.1). If the time counters come first, it is no creature. The engine does not ask.
- *Prototype Portal* exiled with *Myr Welder*: the ability has no exiled card of its own, and the engine refuses its cost {X}.
