# Eightieth wave of host B (W80)

28 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Five more surveys without new cases.

Five questions were played as tables with many cards: one card that watches an event beside many cards that cause it; what a spell costs for every way to cast it; ordinary cards in a game of three players; copies and doubled triggers; hidden cards in the view of a player. Each reported fault was checked again with other scripts and other cards, in a pack with 6,800 cards and in a small one.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A pays the additional mana of Sphere of Resistance when the suspended Rift Bolt is cast | 118.9d, 702.62a | the cast is refused: `cannot_pay`; the player view stops: `InvalidObservation` | without the Sphere |
| 02 | Fiery Temper costs two more mana for its madness cost when it targets Boreal Elemental | 118.9d, 601.2f | it costs nothing more | another target |
| 03 | Weirded Vampire is cast from exile for its madness cost, and with Doc Aurlock it costs one black mana | 702.35a, 601.2f | refused: `cannot_pay` | the full madness cost |
| 04 | A token copy of Canker Abomination enters with a -1/-1 counter for each of the two creatures of B | 614.12, 707.2 | A chooses B, and the token has no counter | Clone |
| 05 | Panharmonicon lets Collector's Cage hide two cards, and A may play both of them | 607.3, 702.75a | A may play only one of them | one hidden card |
| 06 | B leaves the game when Minds Aglow asks for mana, and C is asked next | 800.4f, 101.4 | the question stays with B, and C may not pay | nobody leaves |
| 07 | B leaves the game when Rhystic Study asks for one mana, and A chooses not to draw | 800.4f, 608.2d | A is not asked and draws | B does not pay |

**Please take 01 first.** A suspended card cannot be cast at all beside *Thorn of Amethyst* or *Sphere of Resistance*, and both are ordinary cards.

## How wide each fault is

**01:** also *Lotus Bloom* and *Search for Tomorrow*, and *Staggershock* with rebound. *Ancestral Vision* beside *Thalia, Guardian of Thraben* or *Lodestone Golem* is refused in the same way. Without a tax, and when *Helm of Awakening* takes the tax away, all is right. *Electrodominance* and cascade pay the tax rightly. W69 17 (rebound with buyback) stops with the same message. A ruling of *Rift Bolt* says that additional costs must be paid.

**02 and 03: a madness cast does not see each cost change.** The tax for a target is missing also with *Kopala, Warden of Waves* and *Terror of the Peaks* (3 life). The place it is cast from is missing also for *Aven Interrupter*, whose tax is not paid, and for *Savvy Trader*. *Sphere of Resistance* and *Helm of Awakening* reach the madness cost, and *Aven Interrupter* and *Doc Aurlock* reach flashback. A ruling of *Fiery Temper* names cost increases.

**04:** also *Quasiduplicate* and *Rite of Replication*, and *Banner of Kinship* with *Saheeli's Artistry*. These are the two landed cards that first choose something and then enter with counters for it. A token copy of *Gorger Wurm* gets its counters, and one of *Clockwork Beast* too, because it asks nothing.

**05:** also with *Strionic Resonator*, and *Shelldock Isle* with *Ancient Greenwarden*. *Watcher for Tomorrow* returns both cards. W79 04 and 05 are two exiled cards that stop the game.

**06:** also *Alliance of Arms, Shared Trauma, Collective Voyage* and *Mana-Charged Dragon*, and also when B leaves while A still pays. When B left before the spell was cast, only the others are asked. Votes and tempting offers go on rightly.

**07:** also *Mystic Remora*. When B leaves while the trigger waits on the stack, A is asked.

## Known faults that were met again

- **W61 02 is much wider.** In a turn that another player controls (*Mindslaver, Worst Fears*), these also stop the game: *Lay of the Land, Cultivate, Kodama's Reach, Eladamri's Call, Borderland Ranger, Sylvan Ranger, Coercion* and *Thoughtseize*. *Rampant Growth* and *Diabolic Tutor* are right.
- W34 15 with *Soul Shatter, Crackling Doom, Decoy Gambit, Tempt with Vengeance, Tempt with Glory* and *Tempt with Reflections*. W34 14 with *Murmurs from Beyond* and *Intrude on the Mind*.
- W73 05 with *Jodah, Archmage Eternal*. W61 03 with the channel ability of *Twinshot Sniper*.
- W79 05 with *Clone Shell*, also when both hidden cards are no creatures.

## Checked and right

- **One watching card beside many cards**, 23 events: shuffled libraries (*Cosi's Trickster*), untapped and tapped permanents, targets (*Phantasmal Bear*), cards exiled from graveyards (*Rakshasa Vizier*), counters, attached and unattached Auras and Equipment, cards put into a library, permanents that leave without dying, activated abilities (*Burning-Tree Shaman*), crimes, fights, spells cast from other zones, expend, lost life, cycling, doubled tokens and doubled mana.
- **Costs** with the exact mana and with one less: more than 30 ways to cast (flashback, escape, evoke, overload, dash, blitz, disturb, morph, disguise, prototype, impending, warp, spectacle, surge, cleave, kicker, buyback, entwine, escalate, spree, replicate, offspring, squad, harmonize and others), beside *Sphere of Resistance, Thalia, Guardian of Thraben, Helm of Awakening, Aven Interrupter, Drannith Magistrate* and *Mycosynth Lattice*.
- **Three players:** curses, melee, dethrone, monarch, goad, attacks on planeswalkers, sacrifices and discards of each player, one target for each opponent, simultaneous losses, with players who leave.
- **Copies:** *Twincast* on spells with X, kicker, modes, spree, divided damage, overload and gifts; copies of prototypes, bestowed creatures, back faces, animated lands, Sagas, Classes and Cases.
- **Hidden cards:** discards that another player chooses, searches in the library of another player, face-down permanents that are copied, stolen or returned, piles, *Word of Command* and miracles.
