# Ninety-ninth wave of host B (W99)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Five surveys and one replay without new cases.

Four surveys follow finds of W98: when the engine offers a cast that an effect allows while it resolves, choices that must be made separately for each of several things, two different questions at the same moment, and what "you" means on a card that another player owns. The fifth played the rulings that the first list of W98 had left out. The replay ran the foundation cases with the published card pack.

Each reported fault was checked again with other scripts. "Own" marks these games; the other widths come from the surveys.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| File | What must happen | Rules | Engine | Right |
|---|---|---|---|---|
| 01 | Hallowed Burial moves the commander of A and Grizzly Bears, and A puts the commander into the command zone | 903.9b, 401.4 | only the order of the two cards is asked; the commander goes to the library | the commander alone |
| 02 | Praetor's Grasp takes Necrotic Fumes of B, and A casts it and exiles their own Grizzly Bears as its cost | 109.5, 601.2h | refused; a creature of B is accepted instead | Necrotic Fumes of A |
| 03 | Praetor's Grasp takes Foundry Helix of B, and A casts it and sacrifices Memnite as its cost | 109.5, 601.2h | nothing can pay (`cannot_pay`) | Foundry Helix of A |
| 04 | Daring Discovery discovers Bone Shards, and A casts it, discards Darksteel Relic and destroys Hill Giant | 701.57a, 601.2h | `cannot_pay` after the target; the player view stops earlier (W56 09) | Geological Appraiser |
| 05 | The cascade of Bloodbraid Elf finds Toxic Deluge, and A casts it and pays 2 life | 702.85a, 601.2b | never offered | Pyroclasm |
| 06 | Kor Skyfisher returns the commander of A, and A puts it into the command zone | 903.9b | the first question comes again, without end; the player view stops | the same creature, not a commander |
| 07 | A returns their commander and not Grizzly Bears for Curfew, and puts it into the command zone | 903.9b | nobody is asked; the commander is in the hand | Curfew when each player has one creature |
| 08 | Wrath of God destroys Progenitus, the commander of A, and A puts it into the command zone and not into the library | 903.9b, 616.1f | nobody is asked; it is shuffled into the library | Hallowed Burial |
| 09 | Rest in Peace would exile Progenitus, the commander of A, and A chooses its own replacement effect and then the command zone | 616.1f, 903.9b | every answer is refused (`illegal_object_decision`): the game stops | Progenitus that is not a commander |
| 10 | A chooses Goblin for Kindred Dominance, and Hyena Umbra and not Spider Umbra is destroyed instead of Craw Wurm | 702.89a, 616.1 | the player view stops; the native boundary is right | Day of Judgment |
| 11 | Kederekt Leviathan returns the commanders of both players, and each owner puts theirs into the command zone | 903.9b | the player view stops for B; the native boundary is right | only one commander |
| 12 | Praetor's Grasp takes Frogmite of B, and A, who controls four artifacts, casts it for nothing | 406.3a, 601.2f, 702.41a | refused (`cannot_pay`): it costs the full {4} | Frogmite from the hand |
| 13 | Praetor's Grasp takes Grizzly Bears of B, and Thalia, Guardian of Thraben does not make the creature spell cost more | 406.3a, 601.2f | refused (`cannot_pay`): it is taxed | without Thalia |
| 14 | Dire Fleet Daredevil exiles Swallow Whole from the graveyard of B, and A casts it and taps Hill Giant as its cost | 109.5, 601.2h | refused (`cannot_pay`) | Swallow Whole of A |
| 15 | Praetor's Grasp takes Blazing Shoal of B, and A casts it and exiles Goblin Piker from their own hand | 109.5, 118.9 | not offered while the hand of B has no red card | Blazing Shoal of A |
| 16 | Praetor's Grasp takes Patron of the Akki of B, and A casts it with Goblin offering and sacrifices Raging Goblin | 702.48a, 109.5 | not offered | Patron of the Akki of A |

**Order.** **06, 07 and 01 first:** they lose or repeat the question whether a commander goes to the command zone, in ordinary games of Commander, and with *Sunken Hope* the game never goes on. 08 and 09 belong to the same family, and in 09 the game stops. Then **12 and 13** (one cause; every card that is stolen face down has a wrong cost), **05** together with 10 of W98 (cascade), **02, 03, 14, 15 and 16** (one cause), 11 and 10 (the player view stops), and 04. 13 of W97, 10 and 12 of W98 and the older items of W91, W93, W95 and W96 stay before 12.

## The width of the faults

- **01:** also when the commander belongs to B and only A has two cards to order (own). In a survey also *Terminus*, two commanders of one owner, three players, and *Harmonic Convergence* with *Heliod, God of the Sun* and *Glorious Anthem*. Right: the commander with one card of the other player (own), *Wrath of God, Evacuation, Time Ebb, Gomazoa* (survey).
- **02:** B's *Memnite* can pay the cost of A (own). In a survey also *Soul Exchange* and *Fear of Abduction*, and with *Villainous Wealth, Memory Plunder, Talent of the Telepath* and *Diluvian Primordial*. Right: *Village Rites* and *Bone Shards* of the opponent.
- **03:** in a survey also *Souls of the Lost* ("discard a card or sacrifice a permanent") and with *Villainous Wealth*. Right: *Fatal Grudge* ("a nonland permanent").
- **04:** in a survey also *Walk with the Ancestors, Contest of Claws, Hurl into History* and *Ashaya's Enduring Bond*, and as found cards *Goblin Grenade, Lethal Sting*, and *Disfigure* beside *Thalia, Guardian of Thraben*. A found card with only a target or only a cost is cast.
- **05:** *Hatred* too (own). In a survey also *Bond of Agony, Fire Covenant* and *Fix What's Broken*, and with discover. *Electrodominance* offers them. The ruling of *Toxic Deluge* (2020-08-07) says that X is chosen and paid in a free cast. 10 of W98 may have the same cause: the cascade looks at the cost before it asks.
- **06:** with *Sunken Hope* and a player whose only creature is their commander the game never goes on (own, four rounds with both answers). With *Kor Skyfisher* the only way out is another permanent, so the commander can never be returned. In a survey also *Whitemane Lion, Dream Stalker, Emancipation Angel, Shrieking Drake, Keymaster Rogue, Storm Sculptor, Ancestral Statue, Dust Elemental, Roaring Primadox, Esperzoa, Umbilicus* and *Stonecloaker*. Right: *Unsummon, Man-o'-War* and *Aether Adept*, which have a target.
- **07:** also *Wash Out*, where a color is chosen (own). In a survey also *Consuming Tide, Time Wipe, Words of Wind, Raise the Palisade, Barrin's Spite* and *Rescuer Sphinx*. A commander that **dies** after such a choice is asked. Right: *Evacuation* (own), *Upheaval, Cyclonic Rift* with overload. 01, 06 and 07 and W64 03 look like one cause: another question of the same resolution comes between.
- **08:** in a survey also *Damnation, Toxic Deluge, Diabolic Edict*, the legend rule, a discard, and *Counterspell* on the commander.
- **09:** in a survey also *Leyline of the Void, Samurai of the Pale Curtain, Anafenza, the Foremost, Kalitas, Traitor of Ghet* and *Liesa*. When A chooses the exile effect the game goes on.
- **10:** in a survey also *Extinction, Divine Reckoning* and *Duneblast*.
- **11:** in a survey also *Waterspout Elemental* with kicker. *Evacuation*, a spell, is right.
- **12 and 13 have one cause: the total cost is computed from the blank face-down card**, although it is turned face up before it is announced. *Frogmite* costs {4} and *Grizzly Bears* {2}{G} (own). In a survey the same with *Gonti, Lord of Luxury* and *Thief of Sanity*. Reductions of the card are lost (*Myr Enforcer, Thoughtcast, Ghalta, Primal Hunger, Blasphemous Act* and about fifteen others), and so are the Medallions, *Goblin Warchief, Cloud Key* and the tax of *Aura of Silence*. W84 02 (prowl) looks like the same cause. Right: cards that lie face up in exile or in a graveyard.
- **14:** a creature of B cannot pay either (own). In a survey also *Burn at the Stake, Team Tactics, Disruption Protocol, Shared Discovery, Explosive Singularity, Blood Tribute, Zahid, Djinn of the Lamp* and *The Lady of Otaria*. Right: convoke, improvise and conspire.
- **15:** when B has a red card with mana value 2 in hand, A can cast it and exile A's card (own). In a survey also *Nourishing Shoal, Sickening Shoal* and *Shining Shoal*. Right: *Force of Will*.
- **16:** in a survey also the other four Patrons and *Blast-Furnace Hellkite*. **02, 03, 14, 15 and 16 look like one cause:** "you" in a cost is read as the owner of the card.

## Known faults that are wider

- **W71 01**, a split card with {X} cast while an ability resolves: also a cast that is **paid**, *Expansion // Explosion* with *Chandra, Torch of Defiance* and X = 1 (own); the engine stops (`spell_definition`). In a survey also *Supply // Demand*.
- **W98 10:** also "blight or pay" (*Bogslither's Embrace, Wild Unraveling*), "tap an artifact or pay" (*Disruption Protocol*), *Louisoix's Sacrifice* and *Morkrut Behemoth*. From a survey.
- **W83 04:** also a Siege that is taken with *Confiscate*. **W56 09:** also *Hurl into History*. **W79 12:** also *Zhur-Taa Goblin* beside *Solemnity*. **W55 03:** also *Predator Dragon*. All from a survey.
- **W55 02 and 03**, devour with *Living Death*: also *Gorger Wurm, Mycoloth, Gluttonous Slime, Thromok the Insatiable, Thunder-Thrash Elder, Marrow Chomper* and *Ravenous Gigantotherium*; `[]` is refused too, with nothing to devour. **W64 10:** also *Library of Leng* with a discarded commander. Both from a survey.
- **W58 01**, granted convoke with prototype: also *Woodcaller Automaton, Blitz Automaton, Arcane Proxy, Phyrexian Fleshgorger* and *Steel Seraph*. **W87 12:** cleave beside *Fist of Suns* and *Omniscience* too (*Fierce Retribution, Parasitic Grasp, Path of Peril, Winged Portent, Lunar Rejection, Inspired Idea* and others). Both from a survey.

## What was right

- **Separate choices**, about 500 games apart from 01: attacking tokens that are doubled, tokens and cards that each ask as they enter, doubled triggers with own targets and modes, copies with new targets, counters of several kinds, "may" and payments for each event, and three players.
- **Two questions at once**, about 600 games apart from 06 to 11: a commander with umbra armor, regeneration, *Rest in Peace*, the legend rule, dredge, trigger order; two choices as permanents enter together; madness with *Library of Leng*.
- **Free casts**, a few thousand short games: about 25 effects and 40 kinds of cards. Targets, additional costs, halves and faces with a limit for the mana value, legendary sorceries and prohibitions are right apart from 04, 05 and the known families.
- **Cards of the opponent**, about 2,500 games: about 600 cards with "you control" or "your graveyard", 45 lands, conditions for a cast, buyback, delve and mutate.
- **Shared rulings:** 61 of the last 67. All 1,673 shared rulings are done now.
- **The replay:** all 18,543 files of `compliance/cases/foundation` with `fixtures/cardpacks/supported-playtest` in place of their small packs. 18,415 pass on both boundaries, none fails, and 128 are templates that cannot be played alone. So 12 of W98, which needs the large pack, is an exception.

## Not decided

- **A player concedes while another one pays for a spell:** `A begin_cast ...; C concede;` is refused with `decision_pending` (104.3a). It is the family of W34 14, W48 03 and W51 15 and 16, so there is no new file.
- ***Drannith Magistrate* and cascade:** the engine asks whether to cast and then refuses "yes" (`cast_timing_restriction`). Nothing is lost.
- ***Progenitus* that is milled**, as a commander: it goes from the library into the library, and nobody is asked. 903.9b says "from anywhere".
