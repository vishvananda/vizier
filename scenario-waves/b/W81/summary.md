# Eighty-first wave of host B (W81)

28 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Five more surveys without new cases, and the landed cases in new forms.

Five questions were played as tables with many cards: one card that forbids something beside ordinary cards; one card that changes types, colors or abilities; special permanents under ordinary effects; cards that may be played later from exile or from another zone; commanders. The landed cases were also run with a tax on the battlefield, and with two changes at once (a copy, a stolen or phased permanent, and the game saved and read again after each action). Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A casts the exiled Zurgo Bellstriker of B for its dash cost | 118.9, 702.109a | **the game stops**: `unsupported_mana_cost` | a Zurgo that A owns |
| 02 | A casts the Mulldrifter that Chandra, Torch of Defiance exiled for its evoke cost | 118.9, 702.74a | the evoke cost is not offered: `cannot_pay` | the mana cost |
| 03 | A cannot pay the {2} of Airbending Lesson and also sacrifice Hill Giant for emerge | 118.9a, 702.119a | accepted: Wretched Gryff costs nothing | the {2} alone |
| 04 | A pays one mana for Sphere of Resistance when the defeated Invasion of Zendikar is cast | 118.9d, 601.2f | player view only, **stops**: `InvalidInFlightCast` | without the Sphere |
| 05 | Oblivion Ring is destroyed, and Jace Beleren returns with three loyalty counters | 306.5b, 614.12 | **Jace returns without loyalty and dies** | Banishing Light |
| 06 | Maelstrom Pulse destroys Locker Room, and the Bottomless Pool of another card stays | 709.5 | both Rooms are destroyed | another Room card |
| 07 | Steward of Valeron attacks and taps for a part of the mana that Propaganda asks | 508.1f, 508.1i, 508.1j | **the game stops**: `event_apply` | Grizzly Bears attack, and the Steward pays |
| 08 | A pays one mana for Sphere of Resistance when Cosmic Cube lets A cast Savannah Lions | 118.9d | player view only, **stops**: `RulesFault(ProgramEvaluation)` | without the Sphere |
| 09 | Eternal Witness returns a commander, and its owner takes it into the hand | 903.9b | **the game stops**: `invalid_in_flight_cursor` | a card that is no commander |
| 10 | Unsummon returns Brisela, and its owner puts the commander Gisela into the command zone | 903.9b, 903.9c | nobody is asked, and both cards are in the hand | Gisela alone |
| 11 | The game is saved while Summon: Magus Sisters asks for the target of its random mode | 700.2, 603.3d | the saved game cannot be read: `in_flight_outcome_mismatch` | saved after the target is chosen |
| 12 | A pays one mana for Sphere of Resistance when the encoded Last Thoughts is cast | 118.9d, 702.99a | refused: `illegal_payment_decision` | without the Sphere |

**Please take 05 first, then 09.** 05 kills a planeswalker that comes back, and it is one wording of ordinary cards. 09 stops a game of Commander.

## How wide each fault is

**05: only the wording "When this leaves the battlefield, return the exiled card to the battlefield".** *Oblivion Ring, Journey to Nowhere, Fiend Hunter, Faceless Butcher* and *Leonin Relic-Warder* fail, and a survey also found *Petravark*. The card returns without its loyalty counters (*Jace Beleren*), without "enters with counters" (*Spike Feeder, Walking Ballista, Triskelion, Arcbound Worker*) and without "enters tapped" (*Diregraf Ghoul*). *Thalia, Heretic Cathar* does not tap a returned *Grizzly Bears* either. *Detention Sphere* ("the exiled cards"), *Banishing Light, Zombify* and *Cloudshift* are right, and enters triggers still trigger. It fails in a small pack too.

**04, 08 and 12: a spell that is cast for free in the middle of a resolution, beside a tax.** In all three, the way in which the spell is cast decides:

| Cast by | Native | Player view |
|---|---|---|
| suspend, rebound (W80 01), cipher (12) | refused | refused |
| a defeated Siege (04; each landed case of one pack in which a Siege is defeated, about 47) | right | stops |
| *Cosmic Cube, Talent of the Telepath, Perception Bobblehead, Thrumming Stone, Leaf-Crowned Elder, Sunbird's Invocation, Djinn of Wishes, Dazzling Sphinx* (08) | right | stops, with three different messages |
| cascade, *Isochron Scepter, Spellbinder, Electrodominance* | right | right |

*Thalia, Guardian of Thraben* does the same as the *Sphere* for cipher. *Hellcarver Demon* offers nothing beside the *Sphere*, and that is right: it has sacrificed the lands.

**01:** also *Mardu Scout* and *Kolaghan Skirmisher* with *Hostage Taker*, and *Kolaghan Skirmisher, Mardu Shadowspear* (dash), *Caldaia Strongarm* (blitz) and *Blade Juggler* (spectacle) with *Nightveil Specter*, so it does not come from "mana of any type". A survey found the same with *Gonti, Lord of Luxury* and *Thief of Sanity*, and with impending and surge. The spell for its mana cost is right, and so are evoke, morph and bestow of a card of B with *Hostage Taker* (survey).

**02:** also emerge (*Wretched Gryff*). A survey found the same for bestow, a face-down cast, dash and prototype with *Chandra*, and with *Vaan, Street Thief* and *Conduit of Worlds*. A ruling of *Chandra* names emerge: "You may pay alternative costs such as emerge rather than the card's mana cost." *Light Up the Stage* and *Reckless Impulse*, where the card is played later, offer the evoke cost.

**03:** the sacrificed creature reduces the {2}. A survey found the same for each creature that *Herigast, Erupting Nullkite* gives emerge. A ruling of *Airbending Lesson* says: "you can't pay any other alternative costs".

**06:** also *Echoing Truth*. A Room has only the names of its unlocked doors.

**07:** native stops when the mana of the attacker is needed. The player view stops also when two *Forests* would pay it alone, and also when *Grizzly Bears* attack beside the *Steward*. A survey found the same with *Llanowar Elves* beside *Brave the Sands*, and with *Ghostly Prison, Windborn Muse* and *War Tax*. An attacker without vigilance is right, because it is tapped.

**09 widens W64 01.** Both answers of the owner stop the game, also "leave it to the hand". *Gravedigger* fails too, and a survey found *Mortuary Mire, Ravos, Soultender* and *God-Eternal Bontu*. *Raise Dead* and *Regrowth*, which do not say "may", are right.

**10:** W65 02 is the same for a merged permanent. *Murder* on the melded permanent asks the owner (survey).

**11:** also *Umaro, Raging Yeti*. A trigger with a target and without a random mode can be saved while the question is open (*Flametongue Kavu, Capricious Efreet*).

## Known faults that were met again

- **W74 06 and W75 11 are much wider.** *Turn to Frog* and the +1 of *Oko, Thief of Crowns* stop the effect of *Magus of the Moon*, although 613.6 keeps it. A survey found the same for *Snakeform, Sudden Spoiling* and *Merfolk Trickster*, and for *Painter's Servant, Dryad of the Ilysian Grove, Ashaya, Soul of the Wild* and *Mycosynth Lattice*. *Lignify, Humility* and *Dress Down* are right.
- W52 05 to 08 (something is asked or done as a creature enters beside *Humility*): also *Neverwinter Hydra* and *Frankenstein's Monster*, and beside *Dress Down*.
- W74 07 with *Gideon Blackblade*. W73 04 (*Grafdigger's Cage* and *Soul Summons*). W73 05 with *Fist of Suns*. W65 01 with *Grist, the Hunger Tide, Raised by Giants* and *Clan Crafter*.

## Checked and right

- **Cards that forbid something:** *Teferi, Time Raveler, Drannith Magistrate, Rule of Law, Gaddock Teeg, Containment Priest, Grafdigger's Cage, Angel of Jubilation, Yasharn, Implacable Earth, Collector Ouphe, Karn, the Great Creator, Linvala, Keeper of Silence, Rest in Peace, Solemnity, Platinum Angel, Worship, Silent Arbiter, Ensnaring Bridge* and *Moat*, each beside many cards.
- **Cards that change many objects:** *Blood Moon, Urborg, Tomb of Yawgmoth, Life and Limb, Humility, Opalescence, March of the Machines, Conspiracy, Maskwood Nexus, Painter's Servant, Mycosynth Lattice, Song of the Dryads* and others, in both orders.
- **Special permanents:** Sagas, Classes, Cases, Vehicles, Mounts, Spacecraft, planeswalkers, Battles, level up, reconfigure, bestow, prepared, impending, prototype, face-down cards, daybound cards and Roles under flicker, bounce, theft, copies, phasing and changed counters.
- **Cards played later:** *Light Up the Stage, Prosper, Tome-Bound* and *Bolas's Citadel* with lands, split cards, Adventures, X, kicker and other costs.
- **Commanders:** deaths, exile, tax, damage, "you control your commander", color identity.
- **The landed cases with two changes at once** (so far a copy, a stolen and a phased permanent with the game saved after each action): only 11 is a fault.
