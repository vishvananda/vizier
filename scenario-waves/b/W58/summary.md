# Fifty-eighth wave of host B (W58)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

Two questions: what happens when an effect puts a card onto the battlefield that asks something as it enters? And do the special forms of cards (two parts, convoke, a chosen name) work beside each other?

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A casts Ratchet converted, and Chief Engineer taps for the generic mana because it gives the spell convoke | 702.51a, 702.162a, 712.8c | both boundaries refuse: `cannot_pay` | the front face of Ratchet |
| 02 | City in a Bottle is on the battlefield beside a card with two parts, and A casts a spell | 206.3a | both boundaries stop: `characteristics` | the two-part card is in the hand or the graveyard |
| 03 | A pays for Shock with Relic of Sauron as the only source | 605.3a, 601.2g | both boundaries refuse: `cannot_pay` | A activates the Relic first |
| 04 | Risen Reef puts Hallowed Fountain onto the battlefield, and A does not pay 2 life | 614.12a, 608.2d | the engine refuses both answers: `illegal_target_decision`; the view stops: `IncompleteKnowledge` | Plains on top; the Fountain by Growth Spiral |
| 05 | Matter Reshaper puts Holy Strength onto the battlefield, and A chooses which of two creatures it enchants | 303.4f, 608.2d | the same; the view stops: `InvalidObservation` | only one creature to choose |
| 06 | Elvish Piper puts Gorger Wurm onto the battlefield, and the Wurm devours Grizzly Bears | 702.82a, 614.12a | both boundaries stop: `invalid_in_flight_cursor` | A casts the Wurm; Zombify returns it |
| 07 | Dreamshaper Shaman puts Voice of All onto the battlefield, and A chooses a color | 614.12a, 608.2d | both boundaries stop: `invalid_in_flight_cursor` | Grizzly Bears on top |
| 08 | Flesh and Blood cannot be cast fused after Meddling Mage named Blood | 702.102b, 709.4d, 601.3 | both boundaries **allow** it | Shock is named |
| 09 | Planar Bridge finds Gorger Wurm, and the Wurm devours Grizzly Bears | 702.82a, 614.12a | the engine asks and refuses every answer: `illegal_object_decision`; the view stops | Hill Giant |
| 10 | Chainer puts Living Lore onto the battlefield, and A exiles Shock from the graveyard | 614.12a, 400.2 | player view only, stops: `InconsistentFact` | Zombify returns the Lore |
| 11 | Mirror Universe Intrusion copies a creature that enters prepared and Grizzly Bears together | 722.3c, 707.2 | both boundaries stop: `event_apply` | the token of the prepared creature is the last one |
| 12 | Elvish Piper puts Snake of the Golden Grove onto the battlefield, and B pays the tribute | 702.104a, 614.12a | player view only, stops for the opponent who is asked | A casts the Snake |
| 13 | With Show and Tell A puts Voice of All onto the battlefield and B puts Hill Giant, and A chooses a color | 614.12a, 608.2d | player view only, stops: `IncompleteKnowledge` | B puts nothing |
| 14 | Gyruda puts a milled Clone onto the battlefield, and the Clone copies Grizzly Bears | 614.12a, 707.5 | the engine stops: `unsupported_spell_program`; the view stops: `IncompleteKnowledge` | a milled Grizzly Bears |

**4, 5, 6, 9 and 14 come up in an ordinary game.** All but 14 were sent as a note on the same day. **Please take 4 first:** a revealed land that may be paid for is common beside *Risen Reef*.

## How wide each fault is

**4 and 5. "You may put it onto the battlefield" for a card that was revealed, looked at or exiled.** The player says yes, the card asks its question, and no answer fits. Wrong: *Risen Reef*, *Matter Reshaper*, *Primal Surge*, *Aid from the Cowl*, *Arbiter of the Ideal*, *Fecund Greenshell*, *Parcelbeast*, *Fishing Gear*, *Rulik Mons, Warren Chief*, *Wickerfolk Thresher*, *Illuna, Apex of Wishes*, *The Creation of Avacyn* and *Cosmic Rebirth* (a card from the graveyard). Wrong with every question that was tried: 2 life, a revealed card, a host for an Aura, a creature to copy, a color, a type, a name, a number, an opponent, riot, unleash, tribute. Right with the same questions: a card that a search finds, a card from the hand, and "put it onto the battlefield" without "you may" (*Coiling Oracle*).

**6 and 9. A choice of objects that is not the first step.** The family of W38 05 and W55 02 and 03, now with the ordinary ways: a search, a card from the hand, a card from the library. A creature with devour, and one that exiles cards from the graveyard as it enters (*Living Lore*, *Mimeoplasm*, *Sutured Ghoul*), took the place of the card that a landed case puts onto the battlefield, in three packs. **145 cards stop** (the ones under 10 only in the view of a player), among them *Collected Company*, *Natural Order*, *Tooth and Nail*, *Bribery*, *Show and Tell*, *Garruk, Caller of Beasts* and *Finale of Devastation*. About a third stop the process (6). Of the others, 43 were tried to the end with devour: every one asks and refuses every answer, also "none" (9). *Primal Surge*, *Aid from the Cowl* and *Arbiter of the Ideal* fail here too.

**10.** *Living Lore* returned by *Chainer, Dementia Master*, *Debtors' Knell*, *Ink-Eyes, Servant of Oni*, *Teneb, the Harvester*, *Portal to Phyrexia*, *Rakshasa Debaser* or *Grimoire of the Dead*: the engine is right, the view stops. Right by *Zombify*.

**7.** *Dreamshaper Shaman* with every question that was tried: a color, a type, a name, a number, *Clone*, tribute, a host for an Aura. *Hew the Entwood* with *Blood Crypt* or *Gilt-Leaf Palace* stops in the same way.

**14.** *Gyruda, Doom of Depths* with *Clone*, *Spark Double*, *Diamond Mare* and *Canker Abomination*, from the library of either player.

**12 and 13.** Tribute by *Elvish Piper* or by *Show and Tell*: the player who is asked for the counters has no view. *Show and Tell* with two cards: all eight creatures that were tried and that ask something stop the view. With one card *Voice of All*, *Clone*, *Species Specialist*, *Meddling Mage* and *Shapeshifter* are right.

**2. *City in a Bottle* or *Golgothian Sylex* beside a card with two parts.** 95 of 98 such cards of the pack stop the engine when they are on the battlefield: split cards 31, adventures 34, flip cards 15, prepared creatures 3, modal cards 2 and 10 of 13 cards that transform. To cast one of them while *City in a Bottle* is there stops it too.

**1. Convoke that another card gives.** Six of the eight cards with "More Than Meets the Eye" need generic mana when they are cast converted, and all six are refused: *Ratchet*, *Jetfire*, *Starscream*, *Ultra Magnus*, *Blaster* and *Soundwave*. A payment by hand is refused too. Right: improvise given by *Inspiring Statuary*, convoke for the ordinary spells that were tried, and 389 cards that change a cost.

**3. "Add two mana in any combination of colors" and "of different colors".** The automatic payment never uses such an ability. About 24 cards have one, among them *Relic of Sauron*, *Sage of the Maze* and *Firemind Vessel*. The game goes on if the player activates the ability first.

**8.** *Meddling Mage* and *Nevermore*; every fuse card that was tried (*Flesh // Blood*, *Give // Take*, *Turn // Burn*). Right: each half alone, adventures, modal and converted faces, and a prohibition by mana value (*Gaddock Teeg*, *Brisela*).

**11.** *Mirror Universe Intrusion* with kicker and *Dominion Infiltration*. It stops if another token is made after the token of the creature that enters prepared, also if both creatures enter prepared. Right: one copy alone, and *Storm of Souls*, which returns such cards themselves.

## What shows nothing new

- **Every land of two colors** beside 16,745 landed cases of two packs: each difference comes from the choice of lands or from the script.
- **1,789 sources of mana as the only source and beside five *Wastes***: the costs inside a cost (the Signets) are right.
- **Helpers for convoke, improvise, delve and waterbend** in all five packs, and 30 special cases (*Hogaak*, spells with X, hybrid mana).
- **One permanent of each odd kind** (adventure, room, flip, transform, prepare, Saga, Class, battle, level up, planeswalker) beside the first 8,000 landed cases of two packs: faults 2, 5 and 11.

The cards are in the corpus already, so nothing is promoted by this wave.
