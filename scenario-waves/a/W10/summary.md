# Tenth wave of host A (W10)

23 December 2026. Base `9021ca1320`, kit `K10`, tasks `A431` to `A490`.

| | |
|---|---|
| Cards | 720: 702 accepted, 18 parked (15 engine, 2 lost questions of the runner, 1 grammar) |
| Cases | 1,523, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 1,548 of 1,550 first answers agree. Both differences are errors of the reader (Sword of Fire and Ice: Fortress Crab is blue; Hungry for More: the end step comes one pass later) |
| Audit by the lead | 30 accepted cards, chosen at random, and 5 cards of W10 of host B, its newest wave. The result was predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 25 cards, most of them because a fact was removed or changed after a run. Each one was derived again by hand |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/a/parked/`.

- **An effect stops with `ENGINE FAULT: program_evaluation`**, four cards. *Torment of Scarabs* (118.12a) and *Cruel Reality* (701.21a): the enchanted player chooses at the resolution. *Earthshape* (608.2c): a power
  is compared with "that land". *Alive // Well* (702.102d): the fused cast; other fuse cards work, here no half has a target.
- **The player view stops with `IncompleteKnowledge`**, four cards. *Tooth and Nail* (608.2c), *Seasoned Dungeoneer* (701.44a, the choice of explore) and *Hunt for Specimens* (701.48a, the question of learn): the graph lacks the
  continuation of a visible decision. *Angel of Condemnation* (601.2h): after the ability with exert has exiled a creature, no spell can be paid automatically; a payment by hand works.
- *Bitterblade Warrior* (701.43a): a creature is exerted as it attacks and the next turn is again a turn of its controller: `ENGINE FAULT: event_apply` at the change of the turn. *Champion of Rhonas*, *Clockwork Droid* and
  *Rhet-Crop Spearmaster* have the same fault; their accepted cases have a turn of the opponent in between. An exert that is a cost works.
- *Anep, Vizier of Hazoret* (701.43a): the exerted creature is untapped in the main phase of the next turn of its controller.
- *Vigean Hydropon* (508.1c): "can't attack or block" also stops the other creatures of its controller from attacking.
- *Transmogrant's Crown* (602.2b): "Equip {2} or {B}" takes only {B}. The cause of *Skeleton Shard* from W06.
- *Abomination, Terrifying Titan* (118.7e, 702.193b): the power-up {5}{R/G}{R/G}, reduced by {3}{R/G}, costs {1}{G}{G} instead of {2}{G}.
- *Fear of Infinity* (709.5i, 113.6k): "whenever you fully unlock a Room" does not trigger from the graveyard; the other half of the same ability does.
- *Filth* (113.6b): the static ability from the graveyard gives no swampwalk.
- **The runner loses a question** (608.2d): *T-45 Power Armor* (the kind of the counter after a payment in the upkeep), *Deepfathom Echo* ("you may have it become a copy" after explore).
- *Otterball Antics* (grammar, 707.10): "was cast from anywhere other than your hand" is read as "was not cast from the hand", so a copy that was never cast gets the counter.

**Extended after a reading.** These cards had right facts, but a printed part without a proof. They got a further or a stricter case, and a reader predicted it: Manaforce Mace, Curse of the Bloody Tome, Narcolepsy, So Shiny,
Kaldra Compleat, Glamdring, Buster Sword, Break of Day, Savage Alliance, Saheeli's Directive, Croaking Counterpart, Mass Diminish, Agonizing Demise, Darwin, Glóin, Marisi, Aesi, Shriekmaw, Raven Familiar, Bone Shredder,
Firemaw Kavu, Reveillark, Mulldrifter, Nevermaker, Ray Fillet, The Third Doctor, Akoum Firebird, Akoum Hellkite, Oran-Rief Hydra, Symmetry Sage, Jeong Jeong, Draconautics Engineer, Gratuitous Violence, Gust Walker, Champion of
Rhonas. *Jeong Jeong* was parked first: the automatic payment of the player view had spent a colored land for generic mana, so the last spell could not be paid. With named payments both boundaries agree.

**Known gaps in accepted cards**

- A target without a refused case ("you control", "an opponent controls", the kind): Shining Armor, Ultima Weapon, Horned Helm, Barbed Bloodletter, Iconic Shield, Hidden Blade, Vibranium Strike Gauntlets, Embercleave, Mithril
  Coat, Stolen Stark Tech, Mantle of Tides, Rocket-Powered Goblin Glider, Super Suit, Hylderblade, Biorganic Carapace, Cranial Plating, Bespoke Bo, Poisoner's Apprentice, Wicked Wolf, Poultice Sliver, Blink of an Eye, Tanazir
  Quandrix, Surly Badgersaur. For *Entangling Vines* (the untapped creature) no removal control is possible.
- A declined choice is not shown: Dragon Scales, Dragon Breath, Bitterthorn, Merrow Harbinger, Cosi's Ravager, Mirkwood Meditator, Synth Infiltrator, Stormsurge Kraken.
- Heroic with a spell that has another target: Leonin Iconoclast, Akroan Conscriptor, Favored Hoplite, Akroan Line Breaker, Triton Cavalry, Elite Skirmisher, Anthousa.
- The second age counter: Decomposition, Mana Chains. The land comes back after earthbend: Badgermole, Badgermole Cub, Bumi.
- No card of the kind in the kit or no removal control: Beamtown Beatstick (a battle), Dragonclaw Strike (a monocolored hybrid cost).
- The end of many effects "until end of turn" is not shown.

**Changes of the tool and the briefs**

- The folder for temporary files comes from `kit/host.json` (`tmp`). `scn answer` counts an answer again whose file was moved.
- The brief for the writer has new script forms: an attack on a planeswalker, enlist, disguise, evoke, extort, offspring, explore, a paid sacrifice, a land of the opponent in your turn, and the full cost of a power-up.
- A keyword with a condition needs both states: evoke and a normal cast, echo in a second upkeep, evolve with a creature that is not greater.

**Time and tokens.** 184 minutes from the first writer to the last verdict, with at most three agents. About 11.6 million tokens for the agents: 8.4 million for the writers, 3.2 million for the readers.
