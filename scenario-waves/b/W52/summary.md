# Fifty-second wave of host B (W52)

27 December 2026 (UTC). Base: the preview branch with Landings 35 to 46 (`2565023590d`), kit `B52`. The branch stands on the preview with Landings 39 to 50 (`3335f433c7e`) now.

This wave is no list of cards. It asks one thing: does a card that has lost its text still do something? A game runs twice, once with the card and once with a plain card of the same cost, color and size in its place, and both end states must be equal.

| | |
|---|---|
| Faults found | 8 files in `faults/`, two faults. The first one (files 1 to 3) is repaired by host A since my note of 18:19 UTC |
| Tools | `equal.py` and `hidden.py` in `scripts/scenario-kit/`, and the form `reverse` of `changed.py` |

**The files in `faults/` are no part of the corpus.** They fail on their base, on purpose: each `.check` says what the rules say. Each file was also run with another card that has no such text in the place of the first one, and that game passes.

| No | What must happen | Rules | The engine on this base |
|---|---|---|---|
| 01 | *Murder* destroys *White Knight* under *Lignify* | 613.1f, 702.16b | refused: `no_legal_targets` |
| 02 | A black creature blocks *White Knight* beside *Humility* | 613.1f, 702.16f | refused: `illegal_blocker` |
| 03 | The damage of a black creature destroys *White Knight* beside *Humility* | 613.1f, 702.16e | the damage is prevented |
| 04 | *Ixidron* enters beside *Humility* and turns no creature face down | 614.12 | **the other creatures are turned face down** |
| 05 | *Adaptive Automaton* enters beside *Humility*, and nobody chooses a creature type | 614.12 | the question is asked |
| 06 | *Gorger Wurm* enters beside *Humility* and devours nothing | 614.12, 702.82a | the question is asked |
| 07 | *Fanatic of Xenagos* enters beside *Humility*, and no opponent is asked for tribute | 614.12, 702.104a | the question is asked |
| 08 | *Thief of Blood* enters beside *Humility*, and the counters of the other creature stay | 614.12, 613.1f | **the counters are gone, and the Thief has them** |

## The second fault: "as this creature enters" beside *Humility*

Rule 614.12 checks how the permanent would exist on the battlefield, also with the effects that would apply to it there. Beside *Humility* it would have no abilities, so its own "as this enters" does not apply. The engine does this right for "enters with counters", "enters tapped", copies ("enter as a copy") and for each nonbasic land beside *Blood Moon*. It is wrong for 98 creature cards:

| Text | Cards |
|---|---|
| devour | 16 |
| choose a color | 13 |
| tribute | 11 |
| choose a creature type; amplify | 9 and 9 |
| choose an opponent; choose a player | 7 and 5 |
| choose a card name, a card type; pay any amount of life | 3, 3 and 2 |
| sacrifice, exile, reveal or choose something else | 15, one card each: *Living Lore*, *Shimatsu the Bloodcloaked*, *Primal Clay*, *Sutured Ghoul*, *Wood Elemental*, *Dracoplasm* and others |
| no question, but the game changes | *Ixidron*, *Thief of Blood*, *Neverwinter Hydra*, *Frankenstein's Monster*, *Urborg Lhurgoyf* |

## What is right

All differences that are left were read. They have a reason in the text or in the rules: a type or a color that another card asks for, a cost, an ability that works in another zone or as the spell is cast, a type-changing effect in layer 4 (613.6).

| Question | Games | Result |
|---|---|---|
| Each landed case with a nonbasic land beside *Blood Moon* | 1,588 pairs | only *Urborg, Tomb of Yawgmoth* and *Yavimaya, Cradle of Growth* (known, in work) |
| The same land enters beside *Blood Moon* | 1,190 pairs of landed cases, and each nonbasic land of the packs | right |
| Each landed case with a creature beside *Humility*, first pack | 24,794 pairs | only protection |
| The creature enters beside *Humility*, four packs | 21,357 pairs | protection and the second fault |
| Each creature cast beside *Humility*, five packs | 19,481 cards (some are in more than one pack) | the second fault |
| Each creature with an "enters" ability beside *Torpor Orb*, *Hushbringer*, *Doorkeeper Thrull*, *Tocatli Honor Guard* and *Elesh Norn, Mother of Machines* | about 4,100 cards | right |
| Each creature on the battlefield beside *Humility*, five games each | 38,330 games, two packs | only protection |
| Each card manifested by *Soul Summons*, five games each | 34,525 games, one pack | right |
| Each card in a hand, a graveyard, the exile zone and a library during a long game | 13,810 cards, two packs | right |
| Each creature phased out by *Oubliette*, and phased in again | 7,568 games, one pack | right |

The base changed while the last packs were in work. The rest of these checks runs on the new preview.
