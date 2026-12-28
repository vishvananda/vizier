# Sixty-eighth wave of host B (W68)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

W67 copied permanent spells and left out those that ask something when they enter. This wave did them, and then copied instants, sorceries and abilities. Each copy had to do the same as its original, also when the original had left the stack first. After that came rules that no case names yet, above all the timestamps (613.7). The finds were made as small as possible, and each one was checked with the real cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Adaptive Automaton is copied, the original is countered, and the copy asks for a creature type | 707.10, 614.12a, 608.3f | `engine fault: invalid_in_flight_cursor` | the original is not countered |
| 02 | Nyxborn Wolf is cast as a creature, and Lithoform Engine copies the spell | 707.10, 702.103a, 608.3f | `engine fault: program_evaluation` | the same card, bestowed |
| 03 | A token copy of Shorecrasher Elemental exiles itself and does not return | 111.8, 400.7 | the token returns face down | the card itself |
| 04 | The ninjutsu ability of Ninja of the Deep Hours is copied, and the copy puts the ninja onto the battlefield | 707.10, 702.49a, 702.49c | player view only, stops: `IncompleteKnowledge` | the ability without a copy |
| 05 | Prismari Apprentice has seen a copied Shock, and the next Shock is paid automatically | 601.2h, 707.10 | player view only, stops: `PlayerView autotap`, `IncompleteKnowledge` | the copy has left the stack |
| 06 | The copy of a countered Stifle waits on the stack, and a Shock is paid automatically | 601.2h, 707.10 | player view only, stops: the same | the original is still there |
| 07 | A Bird convokes Everything Comes to Dust, and the copy spares Birds too | 707.10, 702.51c | the copy exiles the Birds | the card itself |
| 08 | Three creatures convoke Ancient Imperiosaur, and the token of the copy has six counters | 707.10, 702.51c, 400.7d, 608.3f | it has none | the card itself |
| 09 | Murktide Regent is cast with delve and copied, and the token has two counters | 707.10, 607.2q, 702.66a, 608.3f | it has none | the card itself |
| 10 | Fear of Abduction exiles Grizzly Bears as its cost, and the token of the copy returns the card when it leaves | 707.10, 607.2q, 608.3f | the Bears stay in exile | the card itself |
| 11 | Harbinger of the Seas is turned face up after Blood Moon entered: Wasteland is an Island | 613.7f, 613.7a | it is a Mountain | Blood Moon enters last |
| 12 | Poppet Stitcher transforms beside Kudo: Poppet Factory sets the tokens to 3/3 | 613.7g, 613.7a | they stay 2/2 | Kudo enters last |
| 13 | A manifested Hill Giant becomes a copy of Grizzly Bears and is turned face up for its own mana cost | 708.10, 701.40b | both boundaries refuse: `unknown_ability` | turned up first, then copied |

**Please take 1, 2 and 4 first, because the game stops.** 11 and 12 may have one small repair: a permanent gets a new timestamp when it turns face up or transforms. 7 to 10 have one cause.

## How wide each fault is

**1: a choice as the permanent enters.** The copy asks for a creature type, a color, a card name, a player or a mode, and the original is no longer on the stack (countered or exiled). Seen with 128 cards, for example *Adaptive Automaton*, *Pithing Needle*, *Cloud Key*, *Story Circle*, *Painter's Servant*, *Phyrexian Revoker*, *Meddling Mage*, *True-Name Nemesis*, *Stuffy Doll*, *Monastery Siege*, *Icon of Ancestry*, *Runed Halo*, *Alpine Moon*, *Nevermore*, *Mox Diamond*. A copy that chooses an object (*Clone*) or a number is right.

**2: every bestow card that is cast as a creature** and then copied, about 50 cards. **This corrects W67**, which said that copies of bestow cards are right; that is true only for the bestowed form.

**3:** only this card. About 200 other tokens that would return after they left the battlefield stay away. A copied Shorecrasher spell does it too, and there the view stops.

**4: all nine ninjas of the survey** (*Ink-Eyes*, *Higure*, *Mistblade Shinobi*, *Okiba-Gang Shinobi*, *Walker of Secret Ways*, *Skullsnatcher*, *Prosperous Thief*, *Moon-Circuit Hacker*). The engine is right.

**5 and 6: the automatic payment stops while a copy waits on the stack**, for both players. Payment by hand is right. 5 was seen with *Prismari Apprentice* only; four other magecraft creatures are right (*Archmage Emeritus*, *Deekah*, *Storm-Kiln Artist*, *Witherbloom Apprentice*). 6 needs a copied spell whose target is an ability, and an original that has left the stack (*Stifle*, *Teferi's Response*). Copies of *Shock*, *Giant Growth*, *Divination* and *Grizzly Bears* are right.

**7 to 10: a copy does not know which objects paid for the original.** Rule 707.10: "If an effect of the copy refers to objects used to pay its costs, it uses the objects used to pay the costs of the original spell or ability." Convoke is wrong with *Everything Comes to Dust*, *Ancient Imperiosaur* and *Zephyr Singer*, delve with *Murktide Regent*, an exiled card with *Fear of Abduction* and *Champions of the Shoal*. A sacrificed or tapped permanent of an additional cost is right in the copies of instants and sorceries. W67 12 to 17 are the same for the kind of cost.

**11:** also *Kudo, King Among Bears* against *Living Plane* and *Godhead of Awe* against *Graaz, Unstoppable Juggernaut*, each manifested with *Soul Summons*. **12:** seen with *Poppet Factory*, the only card of the test packs that can show it.

**13:** with *Cytoshape*, *Mirrorweave* and *Polymorphous Rush*. A face-down card with morph that becomes a copy of a card with morph is right: it is turned up for the copied cost.

## What shows nothing new

- **Copied permanent spells that ask something:** packs 60 to 64 of the test, about 8,500 games with the original gone. The differences are the files above, cards that say "if you cast it", mana that was spent, and the known faults of W67.
- **Copied instants and sorceries:** 9,022 games, 7,314 equal. The other games stop at a question that the script does not answer in the same way, or the card counts copies.
- **Copied abilities:** 3,204 abilities of one pack, with the original countered. 2,710 are equal; the seven stops of the view are the ninjas of file 04.
- **Changed targets:** a spell cast at X and then changed to Y against the same spell cast at Y. 3,693 spells of three packs, and 6,475 illegal new targets. All but three are refused, and those three are right: the cost of the spell had moved or tapped the new target.
- **The source of an ability is gone before it resolves:** 2,745 abilities of one pack. Last known information (113.7a, 608.2h) is right in every difference that was read.
- **Timestamps:** Equipment that moves away and back (613.7e) and stays where it is (701.3), a second flying counter under *Humility* (613.7c), two permanents that enter at the same time for two players (613.7m).
- **A keyword twice, printed and given by another card:** each one works separately for prowess, melee, undying, persist, evolve, extort, dethrone, modular, afflict, frenzy, poisonous, exalted, renown, fabricate, flanking, toxic, riot, bloodthirst, mentor, casualty and conspire.
- **Single rules without a case until now:** a borrowed ability with "only once each turn" from two sources (602.5c), 0 damage is not increased (614.7a), a ninja that enters between the two damage steps (506.3d, 510.4), *Oubliette* (610.4a to 610.4c), replaced draws with *Sindbad* (614.11b).
