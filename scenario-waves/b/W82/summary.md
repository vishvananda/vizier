# Eighty-second wave of host B (W82)

28 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Five more surveys without new cases, and more landed cases in new forms.

Five questions were played as tables with many cards: more cards that forbid or limit something; more cards that are played later or for free; each way in which a permanent enters without being cast; who pays what, when and with which mana; copied and repeated spells. Two more packs of landed cases were run with a tax on the battlefield, and more pairs of two changes at once. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Open the Vaults returns Triskelion and Solemnity together, and Triskelion gets its three counters | 614.12 | **Triskelion gets no counters** | another enchantment |
| 02 | Planar Incision returns Voice of All, and A chooses a color again | 614.12, 614.1c | refused: `illegal_target_decision`, the player view stops: `IncompleteKnowledge` | Ephemerate |
| 03 | Planar Incision returns Clone, which copies Hill Giant and has a +1/+1 counter | 614.12, 707.5 | **the game stops**: `unsupported_spell_program` | Ephemerate |
| 04 | A plays a land, and the game is saved while Retreat to Hagra asks for its mode | 700.2, 603.3c | the saved game cannot be read: `in_flight_outcome_mismatch` | the land comes from Rampant Growth |
| 05 | Thought Reflection makes two draws of one, and Spirit of the Labyrinth allows only the first | 121.2, 614.17 | A draws two cards | without Thought Reflection |
| 06 | A applies Tainted Remedy before Rhox Faithmender and loses three life | 616.1 | the order is not asked | without the Faithmender |
| 07 | Platinum Emperion: A cannot pay 1 life for Mana Confluence during a cast | 119.8, 605.3a | accepted, and no life is lost | without the Emperion |
| 08 | Craw Wurm attacks beside Propaganda while Ramos, Dragon Engine has five counters | 508.1i, 508.1j | **the game stops**: `event_apply` | Ramos with four counters |
| 09 | A casts Grizzly Bears with the mana of a Forest and of Wall of Roots | 601.2g, 605.3a | refused: `cannot_pay` | Llanowar Elves |
| 10 | A casts Mind Stone with two counters of Workhorse | 601.2g, 605.3a | refused: `cannot_pay` | the mana is made before the cast |
| 11 | Ramos attacks and removes its own counters to pay for Propaganda | 508.1i, 508.1j | refused: `cannot_pay` | two Forests pay |
| 12 | Burst Lightning is cast again by rebound without its kicker | 702.88a, 702.33a | refused: `cannot_pay`, the player view stops | Shock |
| 13 | As Foretold with two time counters lets A cast Ice for nothing | 709.3a, 118.9 | refused | four time counters |
| 14 | Stomp is exiled by rebound, and A casts it as an Adventure again | 702.88a, 715.3 | only the creature is cast | Fire // Ice is asked for its half |
| 15 | Experimental Frenzy stops A from suspending Rift Bolt | 702.62a | accepted | without the Frenzy |
| 16 | Mulldrifter that is cast without paying its mana cost has no evoke cost | 118.9a, 702.74a | accepted, for no mana | the free cast alone |
| 17 | The game is saved while the Shock that cascade casts asks for its target | 702.85a, 601.2c | the saved game cannot be read: `invalid_in_flight` | saved after the target is chosen |
| 18 | Reverberate copies Antiquities on the Loose, and the Spirits of the copy get no counters | 707.10 | they get counters | the spell without a copy |
| 19 | Seeds of Strength targets Grizzly Bears three times, and Radiate copies it | 115.3, 601.2c | refused: `no_legal_targets` | Giant Growth |

**Please take 17 and 04 first.** A game that is saved at one of these questions cannot be read again, and both are ordinary games. **Then 09**, which also holds for *Springleaf Drum*.

## How wide each fault is

**04 and 17: games that cannot be saved.** With W81 11 there are now three such moments:

| The open question | Saved and read again |
|---|---|
| the target of a card that cascade, suspend or rebound casts, and of the copy of cipher (*Hands of Binding*) (17) | `invalid_in_flight: checkpoint.play_instruction` |
| the mode of a landfall trigger after a land drop: each *Retreat* and *Felidar Retreat* (04) | `in_flight_outcome_mismatch: checkpoint.idempotency` |
| a random mode with a target (W81 11), and the landed cases of *Gollum, Riddle Master* | the same |

Right: the target of the copy of *Isochron Scepter*; the question whether the card is cast at all; a save after the target; a landfall trigger with only a target (*Roil Elemental, Bojuka Bog*); the mode of a *Retreat* after *Rampant Growth*. All landed cases are being run in this form now, and the list follows with the next wave.

**01:** also *Replenish* with *History of Benalia*, which gets no lore counter. A survey found the same with *Show and Tell*. A ruling of *Solemnity* (2017-07-14) names this case. *Thalia, Heretic Cathar, Doubling Season, Hardened Scales, Root Maze, Containment Priest* and *Humility* that enter at the same time are right (survey).

**02 and 03: "return it with a +1/+1 counter".** *Planar Incision* and *Lilysplash Mentor*, with *Voice of All* and *Adaptive Automaton*. *Zhur-Taa Goblin* stops only the player view, and a survey found the same with *Pharagax Giant*. Persist, undying and a return from the graveyard with a counter are right (survey). It may have the same root as W58 04.

**05:** *Thought Reflection* and *Alhammarret's Archive*, beside *Spirit of the Labyrinth* or *Narset, Parter of Veils*. A survey found the same with *Teferi's Ageless Insight*.

**06:** also *Boon Reflection*. A ruling of *Tainted Remedy* (2015-06-22) says that the player who would gain life chooses the order.

**07:** a survey found the same for *Boseiju, Who Shelters All, Hall of the Bandit Lord, Horizon Canopy* and *Treasonous Ogre*, and beside *Everybody Lives!*. Outside a payment the ability is refused, and that is right.

**08 and 11:** a survey found 08 with *Ghostly Prison, War Tax* and *Elephant Grass*. *Ramos* pays right for a spell, for ward and for a blocking tax (survey).

**09:** also *Springleaf Drum*, and a survey found *Jaspera Sentinel* and *Saruli Caretaker*. The mana can be made before the cast, but not during it.

**10:** a survey found the same for *Pentad Prism* and *Druids' Repository*: one counter for each payment.

**12:** also *Into the Roil*. W69 17 is the same for buyback. A kicked *Burst Lightning* by cascade, hideaway or suspend is right (survey).

**13:** also *Fires of Invention* with two lands, and with four lands *Ice* is right. A survey found *Fire, Wear, Tear* and *Turn // Burn*. The Adventure *Stomp* is right. A ruling of *As Foretold* (2017-04-18) names split cards.

**14:** also *Murderous Rider*, and by suspend (survey, with *Brazen Borrower* too). Cascade and hideaway offer the Adventure (survey).

**15:** also *Greater Gargadon*, and a survey found *Ivory Giant, Crashing Footfalls* and *Knight of Old Benalia*. Beside *Rule of Law, Gaddock Teeg, Silence* and *Ethersworn Canonist* suspend is refused as it must be (survey).

**16:** *Dauthi Voidwalker* and *Release to the Wind*, and a survey found *Fallen Shinobi* and *Shriekmaw*. *Omniscience* refuses it. W81 03 is the same for airbend and emerge.

**18:** also *Double Vision*. A survey found the same for *See the Truth* with *Twincast* and *Double Vision*, and a ruling of *See the Truth* names it.

**19:** also *Agony Warp*. This is the family of W67 11, where *Zada, Hedron Grinder* does not see that a spell targets only one object. A survey found the same for *Precursor Golem* and *Mirrorwing Dragon* with *Seeds of Strength*.

## Known faults that were met again

- **W81 08 and 12 (a free cast beside a tax) are wider.** Paradigm (*Germination Practicum, Improvisation Capstone*) is refused like cipher. Landed cases of ripple (*Surging Flame, Surging Might, Surging Aether, Surging Dementia, Surging Sentinels*), *Velomachus Lorehold, Transcendent Dragon* and *Rashmi, Eternities Crafter* stop only the player view.
- W76 09 (*Pox*): also beside *Tajuru Preserver*, with and without another creature.
- W58 04 with *Primal Surge*. W38 05 (devour) with *Cloudshift* and *Ephemerate*.
- W38 01: a creature that is sacrificed to *Ashnod's Altar* by hand for *Propaganda* is refused on native, and the player view stops with `RulesFault(Characteristics)`.

## Checked and right

- **Cards that forbid or limit:** *Torpor Orb, Hushbringer, Pithing Needle, Stony Silence, Null Rod, Grand Abolisher, Hullbreacher, Notion Thief, Winter Orb, Static Orb*, cards that give hexproof or shroud, cards that let permanents enter tapped, and cards that stop life gain.
- **Ways to enter without a cast:** flicker, end step, reanimation, tokens, from the hand, search, the top cards, face down, transformed, tapped and attacking, under another player's control. With loyalty, defense, lore and other counters, "enters tapped", as-enters choices, Auras and X.
- **Payments:** lands, mana creatures, Treasures, cards that sacrifice themselves, filter lands and restricted mana, for casts, activations, attack and block taxes, ward and "unless you pay".
- **Copies:** all common forms of spells under *Reverberate, Fork* and *Double Vision*, storm, replicate, conspire, casualty and demonstrate, copied abilities, and copies of permanent spells.
- **The landed cases with two changes at once:** no fault that needs both changes.
