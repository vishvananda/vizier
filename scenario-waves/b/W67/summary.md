# Sixty-seventh wave of host B (W67)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

This wave asked two questions of the landed games. What happens when the same card is cast **from exile**, for its cost or free? And what happens when a **permanent spell is copied** and the copy becomes a token? The end must be the same as in the game without the change. After that came single rules that no case names yet. The finds were made as small as possible, and each one was checked with the real cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Reckless Impulse exiles Halvar, and its back face Sword of the Realms is cast from exile | 712.11b, 601.2a | player view only, stops: `recipient payment subject binding` | Halvar itself from exile |
| 02 | Reckless Impulse exiles Frogmyr Enforcer, and it is cast prototyped from exile | 702.160a, 718.3, 601.2a | player view only, stops: `recipient payment subject binding` | the same card for its full cost |
| 03 | Etali exiles Autonomous Assembler, and it is cast free and prototyped | 118.9, 702.160a, 718.3 | nobody is asked, the whole card is cast | the back face of Halvar |
| 04 | Lithoform Engine copies the spell Ulvenwald Captive, and the token transforms | 707.10g, 608.3f, 701.27a | the token does not transform | a token copy of the permanent |
| 05 | The spell Kessig Naturalist is copied at night, and the token enters as Lord of the Ulvenwald | 707.10g, 702.145b, 608.3f | it enters as Kessig Naturalist and stays so | the card itself |
| 06 | Willbender is cast face down, and Lithoform Engine copies the spell | 707.2, 707.10, 708.2 | player view only, stops: `IncompleteKnowledge` | the face-up spell |
| 07 | A Clone of Nezumi Graverobber exiles the last card of a graveyard and flips | 707.2, 707.3, 710.2 | it does not flip | the Graverobber itself |
| 08 | A token copy of Nezumi Graverobber does the same | 707.2, 707.3, 710.2 | it does not flip | the Graverobber itself |
| 09 | Mirrorweave turns the flipped Nighteyes into a copy of Nezumi Shortfang: it is Stabwhisker | 707.3, 110.5, 710.2 | it is Nezumi Shortfang | an unflipped creature becomes the copy |
| 10 | Lithoform Engine copies the mutating spell Dreamtail Heron, and the copy goes on top of the Bears | 707.10, 702.140c, 730.2 | the copy enters as a creature of its own | the card itself |
| 11 | Both modes of Winterflame target Zada, and the copy taps and damages Fortress Crab | 707.10e, 700.2 | no copy is made | one mode |
| 12 | Splinter is cast for its sneak cost and copied, and the token enters tapped | 707.10, 702.190b, 608.3f | `engine fault: event_apply` | the card itself |
| 13 | Overlord of the Mistmoors is cast for its impending cost and copied: the token has four time counters | 707.10, 702.176a, 608.3f | a 6/6 creature without counters | the card itself |
| 14 | Alesha's Vanguard is cast for its dash cost and copied: the token attacks at once | 707.10, 702.109a, 608.3f | the token has no haste | the card itself |
| 15 | Riveteers Decoy is cast for its blitz cost and copied: the token is sacrificed at the end | 707.10, 702.152a, 608.3f | the token stays | the card itself |
| 16 | Walker of the Grove is cast for its evoke cost and copied: the token is sacrificed | 707.10, 702.74a, 608.3f | the token stays | the card itself |
| 17 | Rafter Demon is cast for its spectacle cost and copied: an opponent discards for the token | 707.10, 702.137a, 603.4 | the token does not trigger | the card itself |
| 18 | Midgar, City of Mako lies on top of the library, and Future Sight lets a player play it | 401.5, 715.3, 305.1 | player view only, stops: `offer.library_source` | a Swamp on top |
| 19 | Precognition Field lets a player cast Stomp from the top of the library | 715.3, 601.3e, 401.5 | player view only, refused | the same with Future Sight |

**Please take 18, 1, 2 and 12 first.** In 18 the view stops although nobody does anything: the card only has to come to the top, and the player needs the mana for its Adventure. 1 and 2 stop the view in an ordinary game with a card like *Reckless Impulse*. 12 stops the engine. After that 4 to 11 and 13 to 17, which give a wrong result without a word.

## How wide each fault is

**1 and 2: the second face or the prototype of a card in exile.** 7,871 landed casts from the hand were played again from exile, for the cost of the card. All 97 stops of the view are of this kind, on 39 cards: modal double-faced cards whose back is no land, cards with More Than Meets the Eye, and cards with prototype. The engine is right, and the front of the same cards is right. From the hand and from the top of the library with *Future Sight* the second face is right too. W66 has the same for the graveyard (1, 2, 30 and 31 there).

**3: prototype in a free cast.** The ruling of the prototype cards (14 October 2022) names it. Also with *Scholar of the Lost Trove*. The choice between two faces works for split cards, Adventures and modal double-faced cards: 33 cards with *Etali*, *Muse Vortex*, *Epic Experiment*, *Collected Conjuring* and cascade are right. The file answers with the number of the second face, because the script has no other form yet. W66 33 is the same card kind with *Omniscience*.

**4 and 5: the copy of a double-faced spell.** Rule 707.10g says that the token is a double-faced token. The older rulings of the cards with disturb (2021) and More Than Meets the Eye (2022) say the opposite; the rule is newer. Seen with *Ulvenwald Captive*, *Mystic Skull* and *Kessig Naturalist*. A copy of a spell that has its back face up has the right face (disturb, More Than Meets the Eye, modal cards), and Rooms are right. In 5 the token does not become its back face in a later night either.

**6:** the copy of any face-down spell, also with *Double Major*. The engine is right. A token copy of a face-down permanent is right on both sides.

**7, 8 and 9: a copy of a flip card never has the second half.** *Clone*, *Mirage Mirror*, *Cackling Counterpart*, *Spitting Image*, *Irenicus's Vile Duplication*, *Mirrorweave* and a copied spell. The game in 9 is the example under rule 707.3. The face-down examples under the same rule are right.

**10:** *Lithoform Engine* has a ruling (25 September 2020) that speaks of a copied mutating creature spell and its target.

**11: a spell with two targets that are both the same creature.** *Zada* and *Mirrorwing Dragon* trigger and make no copy (*Winterflame*, *Subtle Strike*, *Hunt Down*, *Seeds of Strength*). Both cards have a ruling for it. With one target the copies are right.

**12 to 17: a copy does not know which cost was paid.** Rule 707.10 copies "additional or alternative costs". W37 16 (warp) has the same cause.

| Cost | File | Cards of the test |
|---|---|---|
| sneak | 12 | all 15 creatures stop the engine |
| impending | 13 | all four Overlords of the test |
| dash | 14 | 16 cards: no haste, and no return at the end step |
| blitz | 15 | 13 cards: no haste, and no sacrifice at the end step |
| evoke | 16 | *Walker of the Grove*, *Vesperlark*, *Nulldrifter*, *Vibrance*, *Catharsis*: no sacrifice |
| spectacle, prowl | 17 | *Rafter Demon*, *Latchkey Faerie*: "if its spectacle (prowl) cost was paid" is not true |

Kicker, multikicker, squad, bargain, surge and emerge are right for the copy.

**18:** the five lands with an Adventure (*Ishgard*, *Jidoor*, *Lindblum*, *Midgar*, *Zanarkand*) with *Future Sight*, *Magus of the Future* or *Experimental Frenzy*, which allow lands and spells. With *Verge Rangers* (lands) the land is right. From exile and from the graveyard these cards are right.

**19:** *Bonecrusher Giant*, *Midgar* and *Smitten Swordmaster* with *Precognition Field*. Split cards, instants and sorceries are right, and so are Adventures from the graveyard with *Kess* and *Festival of Embers*.

## A doubt, no fault

A spell that was cast for its escape cost is copied: the token enters without the counters of "escapes with". Rule 702.138b asks whether the spell "was cast from a graveyard", and a copy is not cast. So there is no file for it.

## What shows nothing new

- **Casts from exile:** 12,701 landed casts again, 7,871 for the cost and 4,830 free ("without paying their mana costs"). The other differences are explained by the card: mana that was spent, "cast from your hand", paradox, the first spell of a turn.
- **Copied permanent spells:** 14,588 landed casts, token against original. In 8,019 games both are equal; about 6,000 cards ask something when they enter and were not compared. The differences are, apart from the files above, counters for mana spent, X, and triggers that see the first token.
- **Copies on the battlefield:** a double-faced card that becomes a copy and transforms (712.9 with both examples), a face-down creature that becomes a copy and is turned up for the copied morph cost (707.3), token copies that transform, a *Clone* that cannot.
- **Copies of cards:** *Flawless Forgery* copies split cards, aftermath cards and modal cards, and each half that may be cast is offered (707.12).
- **Single rules without a case until now:** scry, surveil, proliferate and a search with an empty library still trigger (701.25d); bestow copied (702.103c) and with a dead host (702.103e); the prototype copied (718.3c, 718.3d); a splice with one target gone and copied with its targets kept (702.47d); an exchange of life when a player cannot gain life (119.7); rebound twice (702.88c); cumulative upkeep twice (702.24b); suspend beside a prohibition (702.62c); a flash permission that ends while the spell is cast (601.6a).
