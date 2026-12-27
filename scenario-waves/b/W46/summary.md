# Forty-sixth wave of host B (W46)

27 December 2026 (UTC). Base: the preview branch with Landings 30 to 40 (`83057101cee`), kit `B50`, tasks `B1270` to `B1281`.

This wave is no list of new cards. It is an attack on 132 landed cards that no attack has seen, in the same way as W41 to W45. This time the cards are those that speak of things that leave: "leaves the battlefield", "dies", "exile until", "return", "instead", flashback, last known information. Beside it the random combats and the changed forms of W45 ran on.

| | |
|---|---|
| Faults found | 12, each with its smallest case in `faults/` |
| Cases that pass and show something new | 180, on 126 cards (`more-cases.txt`) |
| Reader | 177 of 180 first answers agree |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Oblivion Ring is destroyed, and the exiled Pacifism enters attached to the creature that its owner chooses | 303.4f | stops: `no pending object choice` | Flickerwisp, Felidar Guardian, Displacer Kitten, Oath of Teferi and Cast Out ask. The same fault: Leonin Relic-Warder. The object that asks in the script can be another one after the repair |
| 02 | Cackling Counterpart with Doubling Season on Soul Warden: the two tokens see each other enter | 603.6a | wrong result | cards that return together (Ever After); a Soul Warden that was there before. The same fault: Rite of Replication with kicker (15 triggers in the place of 25), Mirror Universe Intrusion, Parallel Lives. After the repair the script must order four triggers |
| 03 | A token copy of Swamp Mosquito attacks and is not blocked, and B gets a poison counter | 509.3g, 707.2 | wrong result | the card itself; a Clone. The same fault with all seven cards that were tried: Rysorian Badger, Orcish Squatters, Keeper of Tresserhorn, Merchant Ship, Guiltfeeder, Lim-Dûl's Paladin; tokens of Cackling Counterpart and of Mythos of Illuna |
| 04 | Two creatures with deathtouch kill each other in combat, and A casts Unsummon with an Island | 702.2b | player view only, stops: `IncompleteKnowledge` | only one of the two has deathtouch; mana paid by hand; the next turn. The same with Prey Upon |
| 05 | A token copy of Moonstone Harbinger has triggered once, and A casts one more spell | 603.2h | player view only, stops: `IncompleteKnowledge` | the card itself; a Clone; an activated ability with that limit (Putrid Leech). The same fault: Urza, Powerstone Prodigy and Interface Ace |
| 06 | Will of the Jeskai gives Living End flashback, and it cannot be cast for a cost that does not exist | 118.6 | wrong result | Living End from the hand is refused. The same fault: Past in Flames, Snapcaster Mage |
| 07 | Grasp of Fate is destroyed, and the owner of the exiled Control Magic chooses another creature | 303.4f | stops: `no pending object choice` | the old creature is gone too: then the owner is asked; Cast Out asks always |
| 08 | Kjeldoran Royal Guard and Protector of the Crown: the player chooses which one takes the damage | 616.1 | stops: `no pending object choice` | two Protectors: the player is asked. The number in the script is a guess |
| 09 | Bishop of Binding has exiled two creatures with Panharmonicon, and it attacks | 607.3 | stops: `program_evaluation` | one exiled card. The same fault with a copy of the trigger (Strionic Resonator) |
| 10 | A token copy of Crimson Hellkite cannot spend colorless mana on X | 107.3 | wrong result | the card itself and a Clone refuse it. The same fault: Atalya, Samite Master |
| 11 | A token copy of Gate Smasher comes off a creature whose toughness falls to 3 | 704.5n, 707.2 | wrong result | the card itself; Phyrexian Metamorph as a copy of it |
| 12 | A token copy of Sheltered Valley enters | 614.12 | stops: `program_evaluation` | the card played from the hand; tokens of Lake of the Dead, Kjeldoran Outpost, Heart of Yavimaya |

**1, 2 and 4 come up in ordinary games.** An Aura under *Oblivion Ring* is lost for good, a kicked *Rite of Replication* on a creature that sees others enter, such as *Soul Warden*, gives too few triggers, and after two creatures with deathtouch have killed each other a player can no longer pay automatically in that turn.

**3, 5, 10, 11 and 12 look like one fault.** A token copy lacks something that the card and a *Clone* have. It keeps the plain abilities, but the engine seems not to know that the token has a trigger for "attacks and isn't blocked", a limit of "once each turn", a "spend only" on X, a limit for what it can be attached to, or a replacement for how it enters. So a repair at the place where the token gets its definition may cover all five, and others that are not found yet.

**1 and 7 are the same rule in two places** (303.4f). Older faults of the family: *Rise to Glory* (W04), *Armored Skyhunter* (W13).

**Two doubts, no faults.** *Graceful Antelope* leaves before its trigger resolves, and the land becomes a Plains all the same: 611.2b speaks only of "for as long as", not of "until this creature leaves the battlefield". A copy of *Balor*'s trigger (*Strionic Resonator*) with a new target for one mode is the known question of a copied trigger with modes.

**Random ordinary combats (`scripts/scenario-kit/combat.py`).** In all, 10,000 combats of one turn have run with the pack of 7,300 cards, 6,000 with two players and 4,000 with three. 171 of them show the attacked planeswalker (number 2 of W44), two show number 04 of this wave, and each other game agrees with the model on both boundaries. Games of three turns are running.

**Landed cases in a changed form (`scripts/scenario-kit/changed.py`).** Four forms ran over the first two of five parts of the landed cards: the creature under test phases out and in again, a token copy takes its place, the cast happens in the end step of the other player, and another player owns the card. 25,786 cases fit so far. The token copy found the faults 03, 05, 10, 11 and 12. The other three forms found none; their differences are cards that count spells, permanents or graveyards, and cases that the added cards do not fit.

**The sweep without facts:** the last quarter of the landed permanents is still running. The new faults since W45: none.

The cards are in the corpus already, so nothing is promoted by this wave.
