# Seventy-fourth wave of host B (W74)

28 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B59`. An attack without new cases.

The next 120 cards were attacked ruling by ruling. Then rules without a case were tried: the keyword actions and keyword abilities of 701 and 702 that have few cards, abilities that take effects of other abilities away, the end of combat, and suspend. Each reported fault was checked again with other scripts and other cards. One report was left out because the rules do not decide it.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Victimize returns Clone and Grizzly Bears, and Clone enters as a copy of Hill Giant | 608.2c, 614.1c, 614.12a | **the game stops**: `invalid_in_flight_cursor` | two creatures that ask nothing |
| 02 | Capricious Efreet destroys one of two Onulets at random after its own target returned to the hand | 608.2b, 608.2c | **the game stops**: `program_evaluation` | one of the Onulets returns to the hand |
| 03 | Watchful Naga was exerted, phases out and phases in, and does not untap | 701.43a, 702.26a, 502.1, 502.3 | **the game stops** in the untap step: `event_apply` | the Naga was not exerted |
| 04 | An opponent returns their commander from the graveyard to their hand for Skullwinder | 903.9b, 608.2c | the commander stays in the graveyard, whatever its owner answers; the player view stops: `Graph(IncompleteKnowledge)` | the same card, no commander |
| 05 | Druid's Familiar is not paired any more when Hill Giant phases out | 702.95a, 702.26f, 611.2b | it stays 4/4 | the pair without phasing |
| 06 | Magus of the Moon loses its abilities, and Mishra's Factory stays a Mountain | 613.6, 305.7 | the Factory is no Mountain any more | another creature loses its abilities |
| 07 | Wurmwall Sweeper with four charge counters loses its abilities and is still a creature | 613.6, 721.2b | it is no creature | another creature loses its abilities |
| 08 | Kjeldoran Home Guard attacked and returned to the hand, and its ability still creates a Deserter | 113.7a, 608.2h, 511.2 | no token | another creature returns to the hand |
| 09 | Ghostly Flame makes Lightning Bolt a colorless source, and Sphere of Law prevents none of its damage | 609.7b, 105.2c | 2 of the 3 damage are prevented | without the Flame, 1 damage |
| 10 | Portal Mage lets The Tarrasque attack another player, and a creature of the first player is no legal target any more | 508.5, 508.7a, 608.2b | the Tarrasque fights it | the attack is not changed |
| 11 | A token copy of Nihilith that was cast with suspend cannot attack in the turn in which it was created | 702.62a, 707.2, 302.6 | it attacks | the original has haste and attacks |
| 12 | Lazav, the Multifarious becomes a copy of Skinshifter a second time and uses its ability once more | 707.2, 602.5b | refused: `activation_limit` | two copies first, then one use |
| 13 | A face-down Willbender that lost its abilities cannot be turned face up | 702.37e, 613.1f | it is turned face up | another creature loses its abilities |
| 14 | Glint-Sleeve Artisan can get no counter beside Solemnity, so its controller creates a Servo | 702.123a, 614.17 | neither a counter nor a Servo | the Servo is chosen |
| 15 | Fortress Kin-Guard can get no counter beside Solemnity, so its controller creates a Spirit | 701.63a, 614.17 | neither a counter nor a Spirit | the Spirit is chosen |
| 16 | Cloudfin Raptor does not evolve when Lazotep Plating creates a 0/0 Army and then puts a counter on it | 702.100a, 603.4, 701.47a | it evolves | Grizzly Bears enters, and it evolves |
| 17 | Two Worts give Shock conspire twice, and its controller pays both costs | 702.78b, 601.2b | refused: `cannot_pay` | one of the two costs is paid |
| 18 | Svella, Ice Shaper lets its controller cast Village Rites from the top of the library, and they sacrifice Memnite | 608.2g, 601.2f, 601.2h | player view only: the automatic payment stops: `RulesFault(ProgramEvaluation)` | Divination, without an additional cost |

**Please take 01 to 03 first,** because the game cannot go on. Then 04, which stops the player view in a Commander game, and 06 with 07.

## How wide each fault is

**01: two or more cards enter together and one of them asks something.** Also with *Umori, the Collector* (a card type) and *Xantcha, Sleeper Agent* (an opponent). *Zombify* on each of them is right, *Ever After* with Clone and Grizzly Bears is right, and so is Clone when there is nothing to copy. The message is the one of W58 06 and W58 07, which still fail on this base. A sacrifice happens during the resolution here, and that is perhaps the difference to *Ever After*.

**02:** a ruling of the card names it. The game stops as soon as the target that its controller has is gone and at least one other target is left. When one Onulet leaves, or all three targets leave, the game is right.

**03:** also *Glory-Bound Initiate*. A creature that does not untap because of another effect, or because of a stun counter, phases out and in without a fault. An exerted creature that dies, returns or changes its controller is right as well.

**04:** *Empty the Catacombs* with the same commander is right with both answers. The difference is that the owner chooses the card while the ability resolves.

**05:** also when the Familiar itself phases out, and with *Stonewright*, which keeps the ability that the pair gives. A pair that ends because a creature leaves the battlefield, changes its controller or stops being a creature is right.

**06 and 07: only when an effect of a resolved spell or ability takes the abilities away.** A ruling of the Magus names it. 06: also *Harbinger of the Seas, Stormtide Leviathan, Ashaya, Soul of the Wild, Dryad of the Ilysian Grove* and *Graaz, Unstoppable Juggernaut*, and also *Oko, Thief of Crowns* instead of Turn to Frog. 07: also *Weatherlight Compleated* and *Idol of False Gods*, which are no creatures any more, and *Heliod, God of the Sun*, which becomes one. *Humility, Dress Down, Lignify* and *Kenrith's Transformation* are right with all of them, and so are changeling and devoid.

**08: "at end of combat, if this creature attacked or blocked this combat".** Also *Daredevil Dragster* with two velocity counters: its controller draws no cards. Rulings of both cards name it. *Erg Raiders, Contested Game Ball* and *Cursed Recording* are right when they leave while their ability waits.

**09:** also *Torbran, Thane of Red Fell*, which still adds 2 damage, and the shield of *Avacyn, Guardian Angel* against a color. Protection from red is right.

**10:** also *Misleading Signpost*, and *Genestealer Patriarch*, whose counter still goes on the creature of the first player. Rulings of Portal Mage and of the Signpost name it.

**11:** copies of spells that got haste from *Hall of the Bandit Lord* or *Generator Servant* are right, and so is the original after a change of its controller.

**12:** a ruling of Lazav names it.

**13:** also *Humility, Dress Down* and *Dance of the Skywise*, whose ruling names it. A manifested creature card may still be turned face up for its mana cost, and that is right.

**14 and 15:** rulings of both cards name it. 14: also *Weaponcraft Enthusiast* and *Cayth, Famed Mechanist*. Tribute under Solemnity is right with *Snake of the Golden Grove*.

**16: "if that creature has greater power or toughness" reads the token after its counters.** Also *Evolving Adaptive, Sharp-Eyed Rookie* and *Ray Fillet, Wave Warrior*, and also the Hydra of *Zaxara, the Exemplary*, whose ruling says that it enters as a 0/0 creature.

**17:** also when the second Wort is a copy by *Spark Double*. *Burn Trail* with one Wort is right with both costs paid.

**18:** also *Tormenting Voice* (a discarded card) and *Burn Trail* (conspire). With an explicit payment both boundaries are right. The same spell cast by cascade is right.

## What shows nothing new

- **120 cards ruling by ruling:** twelve of the eighteen faults.
- **Draws that are skipped and draws that are doubled, beside the landed games of four packs:** 6,010 games. Only the loop of W71 18 appears, see below.
- **Bans on casts and entries from the graveyard and the library beside the landed games of a second pack:** 4,953 games, only W73 04.
- **Splice, Incubator tokens, votes, stun counters, cipher, haunt, champion, creatures that enter attacking, first strike and double strike that come between the two damage steps, crew, saddle and station with changed power, and commanders that are stolen, copied, phased out, merged or face down:** all right.

## Known faults in a new form

- **W71 18** (an endless loop after "you may pay. If you do, draw a card"): also when the draw is skipped or doubled, and also *Pedantic Learning, Unifying Theory, Ghostly Pilferer, Papercraft Decoy, Horizon Spellbomb, Azorius Aethermage, Uhura, Xenolinguist* and *Venus, Torn Between Worlds*. *Stark's Ingenuity* does it with {X}.
- **W73 04** (Grafdigger's Cage and a manifested card): also *Yedora, Grave Gardener*, which returns a creature card face down from the graveyard.
- **W64 02** (a commander and the top or bottom of the library): also *Dead Reckoning*.
- **W34 26** (a copied spell whose cost discarded a card): also *Tormenting Voice* copied by conspire.

## Not decided

- *Figure of Fable* has protection from "each of your opponents" for good. Then *Donate* gives it to an opponent. Who the opponents are after that is not clear from 109.5.
- *Fling* with conspire from Wort is refused in each order of the two costs. Perhaps only the script cannot name both.
