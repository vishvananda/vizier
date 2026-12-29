# Eighty-fourth wave of host B (W84)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Fourteen more surveys without new cases, and four runs over all landed cases.

Fourteen questions were played as tables with many cards: targets that change, phasing, several objects at the same time, libraries and searches, one impossible part of a spell or of an ability, merged and face-down permanents, amounts at their limits, dungeons and designations, every kind of object on the stack, choices of other players, "can't" at the moment of a choice, keywords on the cards of another player, copied and stolen spells. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | The player that Render Speechless targets has gained hexproof, and the creature still gets its counters | 608.2b | **the game stops**: `program_evaluation` | both targets legal |
| 02 | Gonti exiled Latchkey Faerie face down, and A casts it for its prowl cost | 702.76a, 601.2a | the prowl cost is not offered | cast for its mana cost |
| 03 | Control Magic phases in during the untap step of A, and the creature that A gets by it cannot attack | 302.6, 502.1 | the attack is accepted | the creature itself phased out |
| 04 | Vulpikeet mutates onto a Soldier token, and B pays for Shock with a Mountain | 702.140c, 730.2 | player view only, **stops**: `IncompleteKnowledge` | Grizzly Bears |
| 05 | Den Protector is turned face up for its megamorph cost beside Doubling Season and gets two counters | 702.37b, 614.1e | one counter | Hardened Scales |
| 06 | A has -3 life, and Death's Shadow is a 13/13 | 107.1b | it is a 16/16 | 3 life |
| 07 | A casts Time Stop while the draw of the monarch is on the stack | 724.1b, 725.2 | **the game stops**: `zone_change` | an enters trigger |
| 08 | Stifle counters the draw of the monarch | 725.2, 115.1 | refused: `no_legal_targets` | an enters trigger |
| 09 | Practiced Offense puts a counter on a creature that is an illegal target for its second sentence | 608.2b | player view only, **stops**: `IncompleteKnowledge` | no answer of B |
| 10 | The first target of Cankerous Thirst has left, and A answers yes to the first question | 608.2b, 608.2d | player view only, **stops**: `IncompleteKnowledge` | both targets legal |
| 11 | The player that Loaming Shaman targets has gained hexproof, and nothing is shuffled into the library | 608.2b | the cards are shuffled into it | the player is legal |
| 12 | B copies Decoy Gambit, which has no targets, with Twincast | 707.10, 115.6 | **the game stops**: `program_evaluation` | not copied |
| 13 | B controls Alexios and Grizzly Bears and cannot choose Alexios for Capital Punishment | 608.2d, 701.21a | accepted, and nothing is sacrificed | the Bears are chosen |
| 14 | A lets the game pay one for X of Stark's Ingenuity and draws a card | 608.2c, 118.12 | player view only, **stops**: `ProgramEvaluation` | paid by hand |
| 15 | Beside Solemnity A cannot choose to blight for Boggart Mischief, and there are no Goblins | 701.68b | yes is accepted, no counter, two Goblins | no creature |
| 16 | B copies Misinformation, whose two targets are cards of B, and leaves the targets unchanged | 707.10c, 608.2b | player view only, **stops**: `InconsistentFact` | A has two cards in the graveyard |
| 17 | Deep Spawn has left when its last ability resolves | 608.2h, 609.3 | **the game stops**: `invalid_resolution_effect` | it is there |
| 18 | Dovin Baan pays his last loyalty for the emblem, and B untaps two of three lands | 114.4, 502.3 | player view only, **stops**: `IncompleteKnowledge` | he has one loyalty left |
| 19 | Fires of Mount Doom has been destroyed, and A casts the exiled Shock and lets the game pay | 611.2c, 601.2g | player view only, **stops**: `IncompleteKnowledge` | paid by hand |

**Please take 14, 18 and 17 first, then 04, 07 and 12.** These six are ordinary games. 14 stops the player view each time that A lets the game pay. 18 stops it in the next untap step after the last ability of *Dovin Baan*. 17 stops the game when the opponent answers with *Murder* or *Unsummon*. 04, 07 and 12: a token with a mutated card, *Time Stop* or *Sundial of the Infinite* against the monarch, *Twincast* on a spell with "for each opponent".

## A correction for the older lists "checked and right"

**An artifact on the battlefield hides some faults of the player view.** 18 stops, but not when any artifact is there (*Ornithopter, Icy Manipulator*). Our games for the surveys had two helper artifacts in play since W71. So the lists "checked and right" of W71 to W84 may miss stops of the player view; what they say about the native boundary stands. The fault files and the landed cases have no such artifacts. The survey games are being played again without them, and the result comes with W85. It may help to know why an artifact changes the answer.

## How wide each fault is

**01:** the spell has two targets, a player who has become illegal and a creature that is legal. Also *Aggressive Negotiations, Perfect Intimidation* (both modes), and the activated ability of *Planeswalker's Favor*. Also with three players when the targeted player concedes. A survey found the same for *Collective Brutality, River's Grasp* and *Planeswalker's Scorn*. An illegal creature with a legal player is right.

**02:** also through *Praetor's Grasp* (survey). When the card is exiled face up the cost is offered, and then W81 01 stops the game: `unsupported_mana_cost` for the alternative cost of a card of another player, now also for prowl (*Auntie's Snitch* through *Hostage Taker*) and freerunning (survey).

**03:** also *Mind Control* (survey). *Control Magic* that was cast in this turn is right.

**04:** also a *Clone* of Grizzly Bears as the lower card. A survey found the same for a melded creature and a token copy of a card, with the new card on top and below, and for each player who pays. A token without a mutated card is right.

**05:** also *Stratus Dancer* and *Hooded Hydra*. *Primal Vigor* is right, and *Doubling Season* doubles the counters with which *Endless One* enters.

**06 widens W77 05** (*Chameleon Colossus*). "Gets +X/+X" or "-X/-X" uses a negative X, in place of 0. Also *Ichor Explosion* after the sacrifice of *Char-Rumbler* (Craw Wurm becomes a 7/5), *Overwhelming Stampede* and *Rush of Blood*. For *Arni, Renowned Champion* too. A survey found the same for about ten more cards, among them *Wild Beastmaster, Call for Blood, Loxodon Lifechanter* and *The Last Ride*. Doubling a negative power, damage, draw and life with a negative number are right (survey).

**07 and 08: triggered abilities without a source.** The monarch, the initiative (both checked here), rad counters and speed (survey). 07 also with *Discontinuity, Sundial of the Infinite* and *Summary Dismissal*. 08 also with *Disallow, Voidslime, Trickbind* and *Consign to Memory*. A survey found the same for *Tishana's Tidebinder* and *Strionic Resonator*. The triggers of the Ring and of a dungeon room are right (survey).

**09:** also with *Ranger's Guile*. When *Unsummon* has returned the creature, it is right. **10:** also with *Ranger's Guile* and *Snakeskin Veil*. The answer "no" is right, and so is an illegal second target. Both stop when a question belongs to a target that is illegal.

**11:** also *Gaea's Blessing, Memory's Journey, Krosan Reclamation* and *Stream of Consciousness*. A survey found the same for *Dwell on the Past, Rite of Renewal* and *Quandrix Command*. The rulings of *Loaming Shaman* and *Memory's Journey* say it.

**12:** also with a target. A survey found the same for *Mega Flare* and *Shellshock*, and with *Reverberate, Fork* and *Aethersnatch*, also with three players.

**13:** *Pox* accepts Alexios too, and then the game stops with `empty_event_transaction`. That widens W76 09, where the creature is the only one. A survey found the same for the creature with *Assault Suit*. *Barter in Blood* refuses Alexios as it must (survey: *Pox Plague, Liliana, Dreadhorde General* and others too).

**14:** also *Depala, Pilot Exemplar* ("reveal the top X cards"). With the mana in the pool it stops too. *Rise of the Hobgoblins* and *Hero of Leina Tower* are right, so the draw or the reveal behind the payment seems to matter. All landed cases that pay by hand were run again with the automatic payment, and no other card stops in this way.

**15:** also *Melira's Keepers* as the chosen creature, alone or beside another creature. A survey found the same for *Sourbread Auntie, Blighted Blackthorn, Scuzzback Scrounger, Gutsplitter Gang, Dream Seizer* and *Warren Torchmaster*, and with *Blossombind*. A cost with blight is refused as it must be (survey). It belongs to W79 11 to 14.

**16:** also with *Aethersnatch*, and with three targets. It stops when the graveyard of A has at least one card and fewer cards than there are targets. With an empty graveyard, or with enough cards, it is right.

**17:** *Murder* and *Unsummon* by the opponent. A flicker and phasing stop the game too. In the run over the landed cases no other ability has stopped because its source had left, besides the known ones with exert.

**18:** also after *Boomerang* and *Hero's Downfall*, in response to the ability or later.

**19:** also a spell that A casts from the hand in the same turn. W56 07 is the case in which *Fires of Mount Doom* is still there and two spells are cast.

## Runs over all landed cases

- **A answers its own spell or ability** with bounce, phasing, a change of control, *Turn to Frog*, a flicker or *Murder* on the target or the source: packs 61 and 64 are complete, 62 in part, about 70,000 games. Four finds: 17, 18, 19, and 10 with other answers. The run goes on.
- **B answers with hexproof or *Unsummon***: about 9,000 cases, one fault (10).
- **One question is answered in another way**: half of packs 62 and 64, about 33,000 games. One find: 14. (*Slight Malfunction*: when its triggered ability is copied with *Strionic Resonator* and the answer names fewer targets than before, the engine stops with `program_evaluation` in place of a refusal.)
- **Every payment by hand becomes an automatic one**: only 14 is new.

## Games that cannot be saved (W81 11, W82 04 and W82 17), second list

All landed cases of the first two of five packs were run with a save after each action. All fail in the two known ways:

| Message | Cards |
|---|---|
| `invalid_in_flight: checkpoint.play_instruction` (a card that is cast by miracle, cascade, rebound, suspend, cipher or an effect asks for its target) | *Arc Blade, Artful Maneuver, Banishing Stroke, Blessed Reincarnation, Blessings of Nature, Bonfire of the Damned, Center Soul, Chimil, the Inner Sun, Consuming Vapors, Demonic Dread, Entreat the Angels, Entreat the Dead, Hands of Binding, Inevitable Betrayal, Mental Vapors, Midnight Recovery, Ojutai's Breath, Paranoid Delusions, Petrified Plating, Phthisis, Profound Journey, Reality Strobe, Revenge of the Hunted, Shadow Slice, Taigam's Strike, Thunderous Wrath, Vanishment, Void Squall, Voidwalk, Wild-Magic Sorcerer, Yidris, Maelstrom Wielder* |
| `in_flight_outcome_mismatch: checkpoint.idempotency` (a trigger asks for its mode or target after a cast or a land drop) | *Balduvian Shaman, Bejeweled Warg, Cosmogrand Zenith, Criminal Past, Djinn of the Fountain, Elven Raft-Steerer, Falthis, Shadowcat Familiar, Felidar Retreat, Gollum, Riddle Master, Hullbreaker Horror, Jeska, Thrice Reborn, Kykar, Zephyr Awakener, Monument to Endurance, Redemptor Dreadnought, Retreat to Coralhelm, Retreat to Hagra, Retreat to Valakut, Silverback Elder, Summon: Magus Sisters, Tectonic Giant, Tiller Engine, Umaro, Raging Yeti* |

## Known faults that were met again

- W71 17: **every change of the target of a mutating spell stops the game**, not only the theft. *Redirect, Deflecting Swat* and *Misdirection* on *Dreamtail Heron*; a survey found the same for *Bolt Bend, Imp's Mischief* and *Spellskite*.
- W77 06 also with *Deflecting Swat, Redirect* and *Commandeer*, W67 11 also with *Seeds of Strength* on *Zada, Hedron Grinder* (survey).
- W69 13 (a discard beside *Library of Leng*, player view): also *Syphon Mind*. *Mind Rot* is right.
- W80 (a turn that another player controls): searches stop too: *Gifts Ungiven, Intuition, Cultivate, Lay of the Land* (survey).
- W63 01 (conjured cards and the payment of the player view): also *Toralf's Disciple*.
- W54 03 (the caster leaves while another player is asked): also *Scheming Symmetry* and *Avatar of Growth* (survey). W58 09: also *Thunder-Thrash Elder* (survey).

## Checked and right

- **Several objects at the same time:** creatures that enter, die or leave together and see each other. No fault.
- **Libraries and searches:** about 1,700 cards that touch a library, with a short or empty library, with *Rest in Peace* and *Leyline of the Void*, saved before each answer. No new fault.
- **Phasing:** cost changes, static effects, triggers on the stack, combat, Auras and Equipment, counters and choices that stay, extra beginning phases. Only 03 is new.
- **Objects on the stack:** 30 kinds of spells and 25 kinds of abilities against counters, copies, new targets, a change of control, a return and the end of the turn. No new fault besides 07 and 08.
- **Amounts:** X = 0 for all landed permanents with X, half and double of an odd or negative number, X on copies. Only 06 is new.
- **Choices of other players:** piles, votes, secret choices, punisher cards, join forces, tempting offers. Only 12 and 13 are new.
