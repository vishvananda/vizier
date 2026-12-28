# Fifty-seventh wave of host B (W57)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

This wave asks one question: can a player pay with the lands on the battlefield? More than half of all landed cases (48,534 of 83,872) start with the mana already in the pool. They never show how a payment with lands is made.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A taps Horizon of Progress for mana, and it is the only land of A: A pays 1 life and gets no mana | 106.5, 106.7 | both boundaries: `engine fault: mana_ability_shape` | a Mountain beside it is tapped for Shock |
| 02 | Relentless Advance puts its counters on a changeling, and the changeling phases out | 701.47a, 702.26b | player view only, stops: `IncompleteKnowledge` | the Army token of the same spell phases out |
| 03 | A foretells Doomskar and pays with the only two Islands | 116.2h, 605.3a | both boundaries refuse: `cannot_pay` | A taps the Islands first |
| 04 | A holds Ruinous Waterbending, controls Grizzly Bears and plays the first land | 601.2b, 701.67a | **the engine process ends** on both boundaries (`unexpected EOF`) | the same without the Bears |
| 05 | A pays 33 for Helix Pinnacle with 33 Forests and lets the game pay | 107.3a, 601.2g | player view only: `no payment ... truncated=true` | X = 32 with 32 Forests |
| 06 | Soul Summons manifests Grizzly Bears, and A turns them up with the only two Forests | 701.40b, 605.3a | both boundaries refuse: `cannot_pay` | A taps the Forests first |
| 07 | A sacrifices Night of the Sweets' Revenge with its own ability, and the Food that it gives a mana ability must help to pay | 601.2g, 601.2h | both boundaries stop: `mana_ability_shape` | seven lands and no Food |
| 08 | A casts Hill Giant with four Mountains while Jade Orb of Dragonkind is untapped | 601.2g, 106.6 | **engine only**: `cannot_pay`. The view of a player is right | Mind Stone in place of the Orb |

**3, 4, 6 and 7 come up in an ordinary game.** 3, 4 and 6 were sent as notes on the same day. **4 is the worst one: please take it first.**

## How wide each fault is

**4. The process ends while the card is only in the hand.** *Ruinous Waterbending*, *Secret of Bloodbending* and *Spirit Water Revival* say "As an additional cost to cast this spell, you may waterbend". The process ends as soon as a player may act and three things are true: the card is in the hand, its owner controls an untapped creature or artifact, and the owner has less mana than the cost of the card itself. With three *Swamps* the game goes on. Every card of the five packs (29,170) was put into the hand in this way, with little mana and with ten lands: only these three. The cards that *must* waterbend (*Water Whip*, *Crashing Wave*, *Benevolent River Spirit*) are right.

**3 and 6. Special actions that cost mana.** Suspend (66 cards), foretell (45), plot (32), and turning a manifested or cloaked card face up for its mana cost (51 and 4 cards). A payment by hand after the action has begun is refused too. Right: the mana is in the pool, or the lands were tapped before. Also right, with lands only: turning a card with morph or disguise face up, unlocking a room, and the companion.

**1.** Only this card. The other 63 cards with "could produce", "among" or a chosen color give no mana or refuse, and the engine goes on. *Mirage Mirror* as a copy of *Horizon of Progress* shows it too.

**2.** Amass on an Army that is already there: *Relentless Advance* or *Treason of Isengard* twice, or once with *Woodland Changeling*. It phases out by *Reality Ripple*, *Oubliette* or *Galadriel's Dismissal*. 60 cards amass. Right: the Army leaves instead (*Unsummon*, *Murder*, *Cloudshift*), other counters (*Battlegrowth*), or it phased out before.

**5.** The limit is exactly 32 lands for one payment, whatever their types. *Genesis Wave* with X = 30 and *Blaze* with X = 40 stop too. A small payment beside 50 lands is right.

**7. A permanent gives a mana ability to others and is sacrificed as a part of the same cost.** Mana abilities are activated before costs are paid, so the mana counts. The enchantment makes a Food when it enters, so in the view of a player its ability can almost never be paid automatically, also with seven lands or more. If the mana of the Food is needed, the engine stops too. The engine alone also stops for *Altar's Reap* with *Joiner Adept* as the sacrifice and for *The World Tree*.

**8.** Seven cards whose mana does something when it is spent: *Jade Orb of Dragonkind*, *Lapis Orb of Dragonkind*, *Scaled Nurturer*, *Gilanra, Caller of Wirewood*, *Biophagus*, *Pyromancer's Goggles*, *Animal Attendant*. While one of them is untapped, the engine cannot pay a generic cost automatically, however many lands are free. 32 similar cards are right.

## Three remarks: right by the rules, but bad for the player

- **The automatic payment of the view sacrifices a creature although lands are free.** With *Phyrexian Altar* on the battlefield, also beside five equal lands, and with *Ashnod's Altar* beside lands of several kinds, it gives up *Grizzly Bears* instead of tapping one more land. *Black Lotus* and *Lotus Bloom* are given up in the same way. Treasures are kept. The engine alone taps the lands beside an Altar, but it gives up about 30 other sources, such as *Tinder Wall* and *Basal Thrull*, which the view keeps. **This is the remark that matters most: a player loses a creature without a question.**
- **The automatic payment taps the land that it animates.** 16 of 39 lands do this although 15 other lands are untapped, and then the land cannot attack: *Mutavault*, *Treetop Village*, *Faerie Conclave*, *Inkmoth Nexus*, *Hall of Storm Giants*, *Cave of the Frost Dragon*, *Forbidding Watchtower*, *Hive of the Eye Tyrant*, *Mobilized District*, *Spawning Pool*, *Den of the Bugbear*, *Soulstone Sanctuary*, *Ghitu Encampment*, *Frostwalk Bastion* and two more. Right: *Creeping Tar Pit*, *Mishra's Factory*, *Raging Ravine* and 20 others.
- **The automatic payment does not look at the colors that a card asks for.** *Azorius Herald* ("sacrifice it unless blue was spent") is sacrificed when A has three *Plains*, an *Island* and a *Forest*. *Tajuru Stalwart* (converge) gets one color from three *Forests*, a *Plains* and an *Island*. 99 cards care about this: sunburst, converge, adamant, "if ... was spent".

## What shows nothing new

- **39,351 landed cases with basic lands in place of the mana pool**, on both boundaries. Besides 3, 5 and 6 every difference comes from the number of lands, from the choice of lands, or from a script that pays by hand.
- **954 cards that change a cost** (9,490 games with automatic payment): only *Cowed by Wisdom*, W56 06.
- **Two *Shocks* after each of 19,500 landed cases**: only *Fires of Mount Doom*, W56 07.
- ***Mirage Mirror* became a copy of 22,083 of 22,287 permanent cards**, and the game went on: only fault 1.
- **All creatures of player A, then of player B, phase out** after 6,000 landed cases of one pack: fault 2 and goad, W56 04.
- **Every permanent alone on the battlefield of A and of B without mana** (86,552 games), every card in the graveyard: right.
- *Humility*, *Overwhelming Splendor*, cards moved between zones and phased-out creatures in pack 64: every difference comes from the text, from a type or from the layers.

The cards are in the corpus already, so nothing is promoted by this wave.
