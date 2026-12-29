# Eighty-sixth wave of host B (W86)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Seven more surveys without new cases, one sweep over all printed mana abilities, and the first part of a sweep that puts each landed permanent into a short turn.

The surveys played: payments by hand, what one card reads from another (two times), the checks before a play is made (two times), about thirty small mechanics, and whole turns of more decks. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A pays for Grizzly Bears by hand with a Mountain and Gruul Signet | 601.2g, 605.3a | refused: "chosen object is not an available mana source" | the automatic payment |
| 02 | Gray Merchant of Asphodel counts five black symbols beside a Room with both doors unlocked | 700.5, 709.4b | it counts three | one door unlocked |
| 03 | A token copy of Waildrifter, a back face, has the mana value 0, and Fatal Push destroys it | 202.3b, 712.8e, 707.8a | the token stays | a Clone of Waildrifter |
| 04 | Umbra Stalker counts the three black symbols of Never // Return in the graveyard | 709.4b | it counts two | Murder in the graveyard |
| 05 | Burn, the red half of Turn // Burn, cannot target Silver Knight (protection from red) | 702.16b, 709.3b | **accepted** | Shock is refused |
| 06 | Echoing Equation, a blue back face, cannot target Karoo Meerkat (protection from blue) | 702.16b, 712.8f | **accepted** | Unsummon is refused |
| 07 | Drogskol Armaments, an Aura cast with disturb, enchants Beloved Chaplain (protection from creatures) | 702.16b, 712.8c | refused: `no_legal_targets` | Grizzly Bears as the target |
| 08 | Runed Halo names Stomp, and Stomp cannot target its controller | 702.16b, 715.3b | **accepted** | Shock with the name Shock |
| 09 | Prophet of Kruphix does not let A cast Nyxborn Wolf with bestow in response | 702.103b, 601.3b | **accepted** | the same without the Prophet is refused |
| 10 | Sigarda's Aid lets A cast Nyxborn Wolf with bestow in response | 601.3b, 702.103b | refused: `sorcery_timing` | Holy Strength |
| 11 | Gaddock Teeg forbids Nylea's Emissary with bestow | 702.103b, 601.3e | **accepted** | the Emissary as a creature may be cast |
| 12 | Nyxborn Rollicker with bestow costs one more under Thalia, Guardian of Thraben | 702.103b, 601.2f | it costs no more | Shock |
| 13 | A manifested Grizzly Bears uses the ability that Midnight Covenant gives it, face down | 708.2, 613.1f | the game wants to turn it face up: `cannot_pay` | face-up Grizzly Bears |
| 14 | Aether Hub pays {R} for Goblin Guide with its energy counter | 601.2g, 107.14 | refused: `cannot_pay` | Mana Confluence |
| 15 | A discards a card to Skirge Familiar, and the mana pays for Vampire Lacerator | 601.2g, 605.1a | refused: `cannot_pay` | Blood Pet |
| 16 | Relic of Sauron pays for Goblin Piker with two mana in any combination of colors | 601.2g, 605.1a | refused: `cannot_pay` | Gruul Turf |
| 17 | Redirect swaps the two targets of Arc Trail | 115.7e | refused: "chosen target is not eligible" | another creature as the second target |
| 18 | Lurrus of the Dream-Den does not let A cast Locker Room, whose mana value is 5 | 709.3a, 601.3e | **accepted**; the player view stops at the payment | Hill Giant is refused |
| 19 | Banefire with X = 2 cannot target Mistmeadow Skulk (protection from mana value 3 or greater) | 702.16b, 202.3e | **accepted** | Murder is refused |
| 20 | A face-down Willbender has prowess from Bria, Riptide Rogue, and A casts Shock | 708.2, 603.3b | player view only, **stops**: `TriggerTextRecipe` | face-up Grizzly Bears |
| 21 | A face-down Willbender has ward {2} from Star Whale, and B pays it | 708.2, 702.21a | player view only, **stops**: `IncompleteKnowledge` | face-up Grizzly Bears |

**Please take 05 to 12, 18 and 19 first**, because the engine accepts what the rules forbid. They look like one fault: before a spell is on the stack, the engine reads the card and not the spell that it will be. Then 01 and 14 to 16, which make cards of many decks useless in a payment, and 02.

## The check before the cast: 05 to 12, 18 and 19

**What was known:** W72 07 to 12 and 22 are legal plays that are refused. **What is new:** forbidden plays are accepted.

- **05:** also the fused spell, *Malice* (of *Spite // Malice*) at *White Knight*, and at *Knight of Grace* with hexproof from black. A survey found it for protection from multicolored too (*Spectrum Sentinel*). A *Twincast* copy cannot get such a target (survey).
- **06:** a survey also found the refusal of a legal target (*Echoing Equation* at *Vodalian Zombie*, which has protection from green).
- **07:** also *Lanterns' Lift* and *Ancestor's Embrace* (survey).
- **08:** with the name Bonecrusher Giant the engine stops *Stomp*, which it must not (ruling of 2020-06-23).
- **09 and 10:** *Vivien, Champion of the Wilds* gives flash too, in a survey also *Yeva* and *Sally Sparrow*. The ruling on *Prophet of Kruphix* of 2013-09-15 and the example of 601.3b speak of exactly these two cases.
- **11:** also *Nikya of the Old Ways*; in a survey *Nullhide Ferox* and *Deafening Silence*, and the other way round *Aether Storm* and *Grid Monitor*, which stop a bestowed spell.
- **12:** *Planar Gate* makes a bestowed *Nyxborn Wolf* cheaper, and *Lyse Hext* does not. A survey found the same for *Vryn Wingmare, Marauding Raptor, Heartless Summoning, Hero of Iroas* and *Geist of Saint Thalia*.
- **18:** also *Elegant Rotunda*. *Cadaver Lab*, with the mana value 1, is refused. *Bottomless Pool* is right.
- **19:** also *Disintegrate* with X = 3. *Stomp* and *Burn* (mana value 2) are refused. The ruling on *Mistmeadow Skulk* names X = 2.
- **Right:** the check on resolution (such a spell does nothing), the costs of split halves and Adventures (*Ruby Medallion, Sapphire Medallion, Thalia, Goblin Electromancer*), *Gaddock Teeg* with *Burn*, *Aether Storm* with *Stomp*, and *Iona* with both halves.

## Mana sources that a payment never uses: 01 and 14 to 16

- **01:** a source whose ability costs mana cannot be named in a payment by hand. Also *Selesnya Signet, Skycloud Expanse* and *Darkwater Catacombs*, for the ability of *Shivan Dragon*, and for *Mana Leak*. A survey found it for *Izzet Signet, Shadowblood Ridge, Cabal Coffers, Prophetic Prism* and *Celestial Prism*, and for ward. The message comes from the script runner. From reading the code we think that a client has the same problem: `pending_payment` offers only sources whose own cost the pool can pay now.
- **The sweep:** each printed mana ability of all landed permanents beside a spell of one mana (2,580 games). The automatic payment uses 2,178 of them. Most of the others have a condition that the board did not meet. We tried the interesting ones again on fitting boards, automatic and by hand. These are **never used in a payment, although the ability works before the cast**:
  - **the cost takes energy (14):** *Aether Hub, Servant of the Conduit* (survey: *Solar Transformer*),
  - **the cost taps other permanents (W82 09):** *Springleaf Drum, Jaspera Sentinel, Citanul Stalwart, Moonsnare Prototype, Heritage Druid, Seton, Krosan Protector, Birchlore Rangers, Urza, Lord High Artificer,*
  - **the cost discards or exiles a card, or sacrifices a Forest (15):** *Skirge Familiar, Overeager Apprentice, Bog Witch, Cadaverous Bloom, Molt Tender, Orcish Lumberjack, Goblin Clearcutter,*
  - **the mana is "in any combination of colors" (16):** *Relic of Sauron, Sage of the Maze, Terrarion, Cascading Cataracts,*
  - and *Wall of Roots* (W82 09).
- *Firemind Vessel, Gwenna, Eyes of Gaea, Component Pouch, Shaman of Forgotten Ways* and *Thornvault Forager* are refused too, but we found no form that works before the cast.
- **Refused by right:** the five Eggs, *Chromatic Sphere, Millikin, Deranged Assistant* and *Lion's Eye Diamond*. Their text says "Activate only as an instant", so they need priority (602.5e).
- **Right:** sources with counters (15 of them), and *Krark-Clan Stoker, Krark-Clan Ironworks, Skirk Prospector* and *Phyrexian Altar* by hand.

## How wide the others are

**02:** a survey found the same for *Funeral Room* and *Defiled Crypt*, and for *Erebos, God of the Dead*, which stays no creature. It is the family of W85 14. **03:** a survey found the same with *Ratchet Bomb, Abrupt Decay* and *Birthing Pod*, and for tokens of *Moonrise Intruder, Insectile Aberration* and *Reflection of Kiki-Jiki*. Our *Insectile Aberration* stays when *Ratchet Bomb* has no counter. **04:** also *Unholy Annex*; it is the family of W83 03.

**13:** also a manifested Island (`unknown_ability`), a manifested *Willbender*, and one that was cast face down. A survey found the same for *Hermetic Study, Claim of Erebos* and *Viridian Longbow*. `is_face_up_action` in `manifest.rs` takes the ability number 0 for "turn face up", and the granted ability seems to have this number. A granted mana ability works (survey).

**17:** also *Twincast* on *Consume Strength*. A survey found the same for *Deflecting Swat*, a kicked *Jilt* and *Incremental Growth*. The same new target for both slots is refused by right. The survey names the place: `query_target_offers.rs` takes the old targets out of the offer, although `copy_spell.rs` checks the final set.

**20:** also *Narset, Enlightened Exile*; in a survey *Sublime Archangel, Nadu* with *Kira*, and *Animal Friend* with *Idolized*. One trigger alone is right. **21:** a survey found the same for *Storvald, Frost Giant Jarl* and *Leather Armor*, and with *Akroma, Angel of Fury*. The ward that is printed on a card with disguise is right.

## W85 09 is withdrawn

It said that a manifested card with morph cannot be turned face up for its mana cost. The engine offers this action under a reserved number that no script can name. The refusal came from our script. The four other faults with the same message (W43 20, W64 11, W68 13, W76 10) hold: the same line works in the game beside them, or the code refuses it openly.

## Known faults that were met again

- W79 11 and 12 (tribute and riot beside *Solemnity*), W81 06 (two Rooms with both doors locked count as the same name), W81 07 (a creature pays its own attack tax), W83 10 (*Knight Luminary*), W85 18 and 19. All from surveys.
- W66 24 (*Rooftop Storm* with a cast from the graveyard): also *Gravecrawler* (survey).
- W64 11 and W76 10 (a face-down cast from another zone): also *Akroma, Angel of Fury* from the graveyard with *Lurrus* (survey).

## Checked and right

- **Whole turns of fourteen more decks** (survey): Goblins, Slivers, Zombies, Dragons, Eldrazi, graveyard, artifacts, planeswalkers, Vehicles and Mounts, Enchantress, Vampires, wheels, three players, partners with commander tax and commander damage. Every result that was judged is right. Four of the decks had one main phase only, and there was no second round with changed boards.
- **Small mechanics** (survey): exert, enlist, banding, poison, rad and experience counters, ward with other costs, hexproof from a color, reflexive triggers, first strike won or lost between the two damage steps, dice, coins, stun counters, the prepared cards, color identity, soulbond, haunt, champion, modular, graft, provoke, support, bolster, adapt, amass, connive, explore, the ring, craft, forage.
- **Payments by hand** (survey): hybrid, twobrid, Phyrexian and snow costs, X with a limit, converge and sunburst, too much and too little mana, a payment that is canceled, delve, improvise, emerge, assist, the cost locked in before a sacrifice.
- **Readers** (survey): cascade, discover, *Counterbalance, Chord of Calling, Green Sun's Zenith, Snapcaster Mage, Past in Flames, Pithing Needle, Surgical Extraction, Coat of Arms, Tarmogoyf*; token copies of a leveler, a Class, a Case, a prototype and a merged permanent.

## Doubtful

- *Game of Chaos* flips its coin without asking its caster to call it (705.2). The odds are the same (survey).
- *Vein Ripper* and *Auntie Ool*: when nobody can pay the ward cost, the game still asks, and only "no" is possible (survey).

## Runs over all landed cases

- **One question is answered in another way:** half of all five packs in this run, about 84,000 games. Nothing new.
- **Each landed permanent in a standard turn:** every second one of them, in its owner's own turn (a spell, an attack with a block, a spell of the other player), 8,000 of 10,957 cards, and in a change of turn, 4,000 of 10,957. Nothing new. The player view gives up *Satyr Hedonist, Reckless Barbarian, Tinder Wall, Catalyst Elemental* and *Darigaaz's Attendant* for mana in an ordinary turn (W85 12 and 13). The sweep goes on.
