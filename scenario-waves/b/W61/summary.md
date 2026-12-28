# Sixty-first wave of host B (W61)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

The question was what the earlier surveys had left out. Two things: the payments of the *other* player, and a turn that another player controls.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A casts Shock with a Mountain while B has the companion Lutri, the Spellchaser | 702.139a, 601.2h | player view only, stops: `IncompleteKnowledge` in the automatic payment | Lutri is outside the game, but no companion |
| 02 | B controls the turn of A with Mindslaver, and A casts Duress | 723.4, 723.5 | **the game stops** on both boundaries: `event_apply` | the same turn without Mindslaver |
| 03 | the same turn, and A casts Willbender face down | 723.4, 723.5, 702.37c | player view only, stops: `InvalidObservation` in the automatic payment | the same turn without Mindslaver |
| 04 | the same turn, and A has Ka-Zar of the Savage Land on the battlefield | 723.4, 723.5, 401.5 | player view only, stops: `InconsistentFact("offer.library_source")` | the same turn without Mindslaver |
| 05 | the same turn, and A cycles Darkwatch Elves | 723.4, 723.5, 702.29a | player view only, stops: `InvalidObservation` in the automatic payment | the same turn without Mindslaver |

**Please take 1 first: it comes up in every game with a companion.** It was sent as a note on the same day.

## How wide each fault is

**1.** All five companions that were tried do it (*Lutri*, *Kaheera*, *Obosh*, *Zirda*, *Umori*), in the turn of either player, with lands and with mana in the pool. If both players have a companion, neither can pay, also not the {3} for the own companion. The owner of the only companion can pay. A payment by hand is right, and so is everything after the companion was taken into the hand.

**2. A card is revealed and stays hidden**, in a hand or in the library. The controlling player sees it twice, as the opponent and as the one who decides for A; this may be the cause. No question is needed: *Duress* on a hand with only a creature stops too. 534 cards that reveal, look, search, scry or surveil were cast in such a turn, and 22 of them stop, among them *Duress*, *Harsh Scrutiny*, *Unmask*, *Treacherous Urge*, *Wakanda Forever!*, *Erratic Explosion* and *Talent of the Telepath*. In the landed cases also searches that show the card (*Eladamri's Call*, transmute of *Dimir Infiltrator*), *Treasure Keeper* and *Aid from the Cowl*. Right: "look at the hand" (*Peek*), scry, surveil, a search without revealing.

**3 and 5. An ability or a cast from a card that only its owner sees**, paid automatically. This is one message for cycling, landcycling, transmute, morph, disguise and "exile this card from your hand". A payment by hand is right.

**4.** The game stops as soon as the turn begins, without any action of A. Eight permanents of the pack do it, all with "look at the top card of your library any time": also *Eladamri, Korvecdal*, *Errant and Giada*, *Falco Spara, Pactweaver*, *Iron Lad, Diverging Destiny*, *Muad'Dib, Prophet Foretold*, *The Reality Chip* and *Daredevil, Man Without Fear*. *Future Sight*, which shows the card to all players, is right.

## What shows nothing new

- **Landed cases in a controlled turn.** 1,700 cases of the turn of A ran while B controlled A by *Mindslaver* or *Worst Fears*, with the same facts: only the four faults above. A script must write `B payment …` there, because B decides.
- **The other player pays.** After 3,100 landed cases a player who does not have priority gets it and casts *Shock*: only the companion.
- **An only target that became illegal.** 5,100 spells and abilities with one target creature, which leaves or gets hexproof: the game ends like the one in which the spell is countered.
- **One permanent for two costs.** 270 costs with mana and a sacrifice: *Lotus Petal* cannot pay both, and a land or *Birds of Paradise* may be tapped for mana and then sacrificed.
- **How a creature was cast.** 940 creatures that ask for a kicker, for mana spent or for "if you cast it", then *Cloudshift*, *Clone* and a token copy: the new object does not remember.
- **The turn ends.** *Time Stop* in the middle of 640 landed games, and *Shock* in the next upkeep.
- ***Word of Command*** with a sample of the cards of its pack; random crowds of 120 cards.

The cards are in the corpus already, so nothing is promoted by this wave.
