# Hundred and third wave of host B (W103)

30 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Eight surveys without new cases.

One survey played every way in which a hidden card becomes visible with the questions that can follow, for every player's view. One copied each ability once. One looked at effects on many cards and at what changes after them. One played the price and the limits of a permission to cast for every form of the cast, and one the last third of the grid of cards with two parts. One played the questions that are asked as a permanent enters by the cards that put or copy it. Two played the landed cards with the longest texts, one by one.

Each reported fault was checked again with other scripts. "Own" marks these games; the other widths come from the surveys.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| File | What must happen | Rules | Engine | Right |
|---|---|---|---|---|
| 01 | God-Pharaoh's Gift creates a token that is a copy of Adaptive Automaton, and A chooses Zombie for it | 707.5, 614.12a | the game stops: `invalid_in_flight_cursor` | a copy of Runeclaw Bear |
| 02 | Elvish Piper puts Anointed Peacekeeper onto the battlefield, and A looks at the hand of B and names Shock | 614.1c, 614.12a | the game stops when A names B: `invalid_in_flight_cursor` | B has no card in hand |
| 03 | Elvish Piper puts Boot Nipper onto the battlefield, and A chooses a lifelink counter for it | 614.1c, 614.12a | the game stops: `event_apply` | Boot Nipper is cast |
| 04 | Convulsing Licid is activated twice for Hill Giant, and the ability that resolves second leaves it where it is | 701.3b, 608.2c | the game stops: `event_apply` | it is activated once |
| 05 | Kotis lets A cast Night Clubber from the graveyard for its blitz cost, and three other cards are exiled for it | 702.152a, 118.8, 601.2f | refused with the three cards named; without them the native boundary accepts, and nothing is exiled | the normal cast |
| 06 | Kotis lets A cast Wretched Gryff from the graveyard for its emerge cost, and the sacrificed Hill Giant pays for four mana | 702.119a, 601.2f | refused: the reduction is lost | the same cast with Karador, Ghost Chieftain |
| 07 | Reenact the Crime copies a Room, A casts the copy as Lecture Hall, and the token has only that name | 709.5, 709.5d, 707.12 | the token is named Restricted Office | the copy is cast as Restricted Office |
| 08 | Double Major copies Zhur-Taa Goblin, and A is asked once for the riot of the copy | 702.136a, 614.12a | A is asked twice; the player view stops at the second question (`IncompleteKnowledge`) | a copy of Rakdos Cackler |
| 09 | Spider-Verse copies Clone and gives the copy haste, the token enters as a copy of Hill Giant and attacks | 400.7a, 613.1f, 707.10f | the token has lost haste, and the attack is refused | a copy of Grizzly Bears |

**Order.** 10 of W101, 16 of W100, 04 and 07 of W102 stay first. **Then 01, 02, 03 and 08 together:** each way to put or copy a permanent has its own gap for the questions that are asked as it enters, and *Sneak Attack, Elvish Piper* and *God-Pharaoh's Gift* are played. **05 together with 07 of W102:** an extra price is forgotten for one form of the cast. Then 06, 09, 07 (with W90 03 and W90 04) and 04.

## The width of the faults

- **01:** *Voice of All* and *Clone* with something to copy, and *Nexus of Becoming* with *Voice of All* (own). In a survey also *Meddling Mage* and *Primal Clay*. Both cards let their controller pick the card while the ability resolves. Right: *Feldon of the Third Path*, which has a target, with *Voice of All* and *Clone*, and *Clone* with nothing to copy (own).
- **02:** also by *Sneak Attack* and *Chord of Calling*, and *Sorcerous Spyglass* by *Thran Temporal Gateway* (own). In a survey also by *Genesis Wave, Genesis Ultimatum, Wargate, Whir of Invention, Tezzeret the Seeker, Tinker, Reshape* and *Arms Race*. Right: the card is cast, and *Reanimate* (own).
- **03:** *Wingfold Pteron, Flycatcher Giraffid* and *Helica Glider* by *Elvish Piper*, and *Boot Nipper* by *Sneak Attack* and *Show and Tell* (own). In a survey also *Grimdancer, Ferocious Tigorilla* and *Denry Klin, Editor in Chief*, and by *Aether Vial, Genesis Wave* and *Bribery*. Right: *Reanimate, Chord of Calling*, and riot by *Elvish Piper* (own).
- **04:** *Leeching Licid*, and also when the second ability has another target: the Licid must move (own). In a survey all eleven Licids when *Lithoform Engine* copies the ability. Right: two different Licids on one creature (own).
- **05:** *Caldaia Guardian* with *Kotis*, and *Night Clubber* with *Exploration Broodship*, where no land is sacrificed (own). In a survey also *Riveteers Decoy, Girder Goons, Mayhem Patrol, Plasma Jockey* and *Sabin, Master Monk*. Right: the normal cast is refused without the price, and so is dash (own); evoke, impending and mutate.
- **06:** *Elder Deep-Fiend* with *Kotis*, which can be cast only for its full emerge cost, and *Wretched Gryff* with *Exploration Broodship* (own). In a survey also *Vexing Scuttler*. Right: a cast from the hand (own).
- **07:** *Locker Room*: *Abrupt Decay* may target it although its mana value is 5 (own). In a survey also *Awakening Hall, Steaming Sauna, Dusty Parlor* and *Torture Pit*, and by *Narset, Enlightened Exile*. Color, rules text and the unlocked door are right. Right: *Lithoform Engine* on a Room spell, and *Copy Enchantment*.
- **08:** *Boot Nipper* with *Double Major*, and *Zhur-Taa Goblin* with *Lithoform Engine*. The native boundary goes on after a second answer (own). In a survey also *Gruul Spellbreaker, Frenzied Arynx* and *Wingfold Pteron*. Right: the card is cast, and a copy of *Voice of All* (own).
- **09:** *Phyrexian Metamorph*, and *Mizzix, Replica Rider* with *Clone* (own). In a survey also *Nalfeshnee*, and *Stunt Double* and *Sakashima the Impostor*; the ability "sacrifice this permanent" is lost too, so the token stays. Right: a copy of *Voice of All*, and *Clone* itself with the haste of *Generator Servant* (own).

## Known faults that are wider

- **W66 09** (delve and cards that are exiled as a cost): also with *Kotis*. *Gurmag Angler* stops the game (`zone_change`; own).
- **04 of W102:** also *Choked Estuary, Port Town, Unclaimed Territory, Multiversal Passage, Heart of Yavimaya* and *Lotus Vale*. **07 of W102:** also *Egon, God of Death, Flamescroll Celebrant* and *Augmenter Pugilist*. From surveys.
- **W59 04** (myriad): with every card that asks something as it enters, and also when *Duke Ulder Ravengard* gives it. **W59 05:** also *Shapeshifter, Boot Nipper, Rakdos Cackler* and *Nameless Race*, with *Minion Reflector* and *Bramble Sovereign*. **W74 01:** *Victimize* also with riot, unleash and *Spark Double*. From a survey.
- **W58 04, 06, 09, 10 and W95 05** (devour and other questions for several objects): also by *Aether Vial, Sneak Attack, Show and Tell, Chord of Calling, Bribery*, blinks, *Mimic Vat* and *Living Death*, with *Gluttonous Slime, Wood Elemental, Living Lore* and *The Mimeoplasm*. From a survey.
- **W35 15** (order of *Hardened Scales* and *Doubling Season*): the question comes now for a cast. For a creature that is put or copied it does not. From a survey.
- **W90 03:** also *Mila, Crafty Companion* and *Halvar, God of Battle* by *Reenact the Crime*. **W66 33:** also a copy of *Arcane Proxy*. **W67 01:** also the back face of *Mila, Crafty Companion* with *Thief of Sanity* and *Nightveil Specter*. **W66 16:** also *Niv-Mizzet, Supreme*. **W34 03:** also *Founding the Third Path*. **W83 03:** also *Sunbird Standard*. From surveys.

## What was right

- **Hidden cards:** about 7,600 games with 92 ways and 81 questions. Only the view stops of W102 04 came back, and 02 and 03.
- **Copied abilities:** 2,351 abilities played alone and with one copy, and about 190 cards by hand. Only 04. About 21,000 listed abilities were not tried.
- **Effects on many cards:** about 540 effects; the set of affected cards never changed afterwards.
- **Price and limits of a permission:** about 1,300 pairs; the rest is right, also exile and counters that follow such a cast, and the limit of one cast each turn.
- **Cards with two parts, last third:** about 1,100 pairs; only 07 and known faults.
- **Questions as a permanent enters:** 2,937 pairs, 2,485 right on both boundaries, 254 without a result.
- **The longest texts:** 159 cards; 01 and 09, and three known faults.
- **The landed cases with the two players exchanged:** 82,290 cases. 57 differences, all in games with three players, where the exchange changes the order of the seats.

## Not decided

- **Conspire beside another sacrifice** (*Wort, the Raidmother* with *Fling*): refused, but the runner may be the reason.
