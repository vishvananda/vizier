# Fifty-sixth wave of host B (W56)

27 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

This wave asks one question: does the game go on after a card has done its work? Something leaves, phases out or is copied, and then a player casts one or two more spells and lets the game pay for them.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Disenchant destroys Flayer Husk while its Germ carries it, and A casts Shock | 702.92a, 704.5f | player view only, stops: `IncompleteKnowledge` at the payment | the Germ is killed and the Husk stays |
| 02 | Mabel dies while she carries the Cragflame that she created, and A casts Shock | 704.5n | the same as 01 | Grizzly Bears carry Cragflame, and Mabel dies |
| 03 | Femeref Enchantress is phased out by Oubliette, and Oubliette is destroyed: no card is drawn | 702.26b, 603.10a, 610.4 | **wrong result**: she draws a card | Grizzly Bears are phased out, and she draws |
| 04 | A goads all creatures of B, B phases one of them out, and A casts Shock | 701.15a, 702.26b | player view only, stops: `Construction` at the payment | the same without the goad |
| 05 | Stark's Ingenuity enters, A says that X is 1 and lets the game pay | 107.3f, 118.12 | player view only, stops: `RulesFault(ProgramEvaluation)` at the payment | A names the Island and commits |
| 06 | Cowed by Wisdom asks B for one mana for a block, and B lets the game pay | 509.1d, 509.1e | player view only, stops: `InvalidObservation` at the payment | A has no cards in the hand, so the block is free |
| 07 | A activates Fires of Mount Doom and casts two Shocks from the hand | 603.7a, 603.7b | player view only, stops: `IncompleteKnowledge` at the second payment | two Shocks without the activation |
| 08 | Treasure Keeper reveals Altar's Reap, A casts it free with a sacrifice and lets the game pay | 601.2h, 608.2g | player view only, stops: `InvalidObservation` | A commits the payment by hand |
| 09 | Daring Discovery discovers Shock, and A casts it with a target | 701.57a, 601.2c | player view only, stops for player B: `IncompleteKnowledge` | it discovers Grizzly Bears |

**1, 4, 7 and 9 come up in an ordinary game.** 1 and 2 were sent as a note on the same day.

## How wide each fault is

**1 and 2. The Role fault of W55 01 is one case of a larger one.** Two attached objects, one of which created the other, and the creator leaves: for the rest of the turn no player can pay for a spell in the view of a player. The next turn is right again.

- **64 Equipment cards** do this when they leave while their own token carries them: living weapon (*Batterskull*, also with its own ability that returns it to the hand), job select, "For Mirrodin!", and those that create a creature and attach themselves. *Boomerang* does the same as *Disenchant*.
- *Mabel, Heir to Cragflame*, *Iron Hills Blacksmith*, *Moira Brown, Guide Author* and *U.S.Agent, John Walker* create an Equipment token. The view stops if that creature carries its own token and dies.
- Right: the token dies and the Equipment stays; the Equipment is on another creature; *Goblin Morningstar*; *Kaldra Compleat*, which Disenchant does not destroy.

**3. Phased in too early.** The creature phases in immediately *after* Oubliette has left (610.4), so it must not see Oubliette leave. Eleven creatures see it: *Femeref Enchantress*, *Super Shredder*, *Nefarious Imp*, *Genku, Future Shaper*, *Starfield Mystic*, *Wicked Visitor*, *Savior of the Sleeping*, *Ashiok's Reaper*, *Warehouse Tabby*, *Neva, Stalked by Nightmares* and *Knight of Doves*. Right: another permanent leaves while the creature is phased out, and the same with "exile until this leaves" (six cards).

**4. A goaded creature is phased out.** All payments stop until the creature phases in at the start of its controller's next turn. If *Oubliette* phased it out and is destroyed, the payments stay broken even after the creature is back. The goad may come from a spell (*Disrupt Decorum*, *Besmirch*) or from an Aura that is phased out with the creature (all *Impetus* Auras, *Redemption Arc*, *Acquired Mutation*, *The Sound of Drums*). A creature that is goaded after it phased out is right.

**5.** *Depala, Pilot Exemplar* stops in the same way. Both say "you may pay {X}" and then draw or reveal X cards. *Rise of the Hobgoblins*, *Vigil for the Lost* and *Hero of Leina Tower*, which ask for X in the same way, are right. The landed cases of both cards pay by hand and hide the fault.

**6.** Also when the creature attacks. The amount is the number of cards in the hand of the *other* player, which everybody may count. The landed cases of the other taxes on attacks and blocks are right without a payment by hand, too.

**7. After Fires of Mount Doom was activated, the second payment of the turn stops**, whatever is played: two spells from the hand, the exiled card and a spell, a land and a spell, a spell and the ability again, or a spell of player B. One spell alone is right. No other card does this: after 756 other cards with an effect that waits in the same turn ("when you next cast", "whenever ... this turn", "you may play it this turn"), two *Shocks* are right.

**8.** It needs a card that the resolving effect itself has just revealed or exiled: *Treasure Keeper* and *Collected Conjuring* (there `has no payment ... truncated=true`), with a sacrifice or a discard as the additional cost (*Village Rites*, *Fling*, *Thud*, *Rite of Consumption*, *Wild Guess*). Right: cascade and discover, *Rishkar's Expertise* from the hand, *Goblin Dark-Dwellers* from the graveyard.

**9.** All five instants and sorceries with discover that I could play: *Daring Discovery*, *Walk with the Ancestors*, *Zoyowa's Justice*, *Contest of Claws*, *Hurl into History*. Discover by an ability (*Geological Appraiser*, *Trumpeting Carnosaur*, *Etali's Favor*) and cascade are right.

One remark without a file: *Karn, Living Legacy* says "Pay any amount of mana". If the payment is left to the game, the engine pays nothing, and the view of a player pays all it can. The rules do not say which one is right, but both boundaries should do the same.

## What shows nothing new

- 1,071 permanents that return together with another one, 742 permanents that count something as they enter: right.
- **All pairs of two triggers on the same event** that each do or ask something: life gain, draw, death, entering, casting, attacking, end step; about 7,000 games in both orders.
- All creatures leave after one landed case of each card (*Evacuation*, one pack), all permanents leave (*Devastation Tide*, 1,900 cards), a second copy of the card stands beside it (7,800 cases), all creatures of player A phase out (2,500 cards). Only 2 and 4 were found in this way.
- **Each of 1,316 Auras and Equipment cards that a creature carries while it is phased out by *Oubliette* and comes back**: the game goes on as if another creature had been phased out, but for 4.
- **About 2,700 landed cases that pay by hand, without these lines**: both boundaries pay by themselves. This is how 5, 6, 7 and 8 were found. The other differences are two correct ways to pay with different lands.
- ***Mirage Mirror* becomes a copy of each permanent card of the first pack** (5,247 cards), also of 114 cards that choose something as they enter. It has no chosen color or type then, and the game goes on.
- *Humility*, *Overwhelming Splendor*, *Dress Down* and the phased-out creatures in packs 62 and 63: every difference comes from the text, from a type or from the layers.
- Two *Shocks* after each of 5,000 landed cases of two packs, as far as the survey is finished: right.

The cards are in the corpus already, so nothing is promoted by this wave.
