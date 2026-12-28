# Fifty-ninth wave of host B (W59)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

W58 asked what happens when an effect puts a card onto the battlefield that asks something as it enters. This wave asks the same for **copies**: a permanent that enters as a copy, a token that is a copy, and a permanent that leaves and comes back.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Clone copies Rakdos Drake, and the Clone enters with the counter of unleash | 707.5, 702.98a, 614.12 | **no stop, a wrong result** on both boundaries: A is not asked, and the Clone enters as 1/2 | a token that copies the Drake (Electroduplicate) |
| 02 | Clone copies Shapeshifter, and A chooses the number 3 for the Clone | 707.5, 614.12a | **no stop, a wrong result** on both boundaries: A is not asked, and the Clone is 0/7 | Shapeshifter is cast; a token that copies it |
| 03 | Clone copies Gorger Wurm and devours Grizzly Bears | 707.5, 702.82a, 614.12a | the view of the **opponent** stops: `InconsistentFact` (`decision.devour.program`) | a token that copies the Wurm |
| 04 | Voice of All with myriad attacks B, and A chooses a color for the token that attacks C | 702.116a, 614.12a | both boundaries stop: `unsupported_spell_program` | Hill Giant with myriad |
| 05 | A pays for Flameshadow Conjuring, and the token of Zhur-Taa Goblin enters with a counter | 608.2d, 702.136a, 614.12 | both boundaries stop: `no_pending_command` | Grizzly Bears; a creature that asks for a color |
| 06 | Gorger Wurm with myriad attacks B, and the token that attacks C devours Grizzly Bears | 702.116a, 702.82a, 614.12 | **no stop, a wrong result** on both boundaries: A is not asked, and the token enters as 5/5 | a token by Cackling Counterpart |

**Please take 1, 2 and 6 first.** They give a wrong result without a stop.

## How wide each fault is

**1 and 2. A question whose answer is a number is lost when a permanent enters as a copy.** All 14 creatures with unleash of the five packs (*Rakdos Cackler*, *Thrill-Kill Assassin*, *Exava, Rakdos Blood Witch* and others), and "choose a number" or "pay any amount of life": *Shapeshifter*, *Nameless Race*, *Minion of the Wastes*, and *Phyrexian Processor* with *Sculpting Steel*. Riot and tribute are questions of the same kind; there the engine stops instead (W37 02, still open). Every other question is asked: 138 creatures, 50 enchantments, 45 lands and 34 artifacts with their own copiers (*Clone*, *Copy Enchantment*, *Vesuva*, *Phyrexian Metamorph*, *Sculpting Steel*).

**3.** 33 creatures that ask for objects: devour, amplify, "sacrifice any number of" (*Shimatsu the Bloodcloaked*, *Wood Elemental*, *Dracoplasm*). The engine is right and accepts the answer.

**4 and 6. Myriad never asks the question of the token.** 54 creatures of two packs stop the engine with *Corporeal Projection* or *Legion Loyalty*: a color, a type, a name, a number, an opponent, tribute, riot, and a card that enters as a copy itself (*Clone*, *Phyrexian Metamorph*). If the question asks for objects, nothing stops and the question is only left out (6): devour, *Shimatsu the Bloodcloaked*, *Devouring Hellion*, and *Living Lore*, which does not exile a card although it must. *Blade of Selves* does both, and that is a common card for several players. The same with *Firbolg Flutist*, *Ironwill Forger* and *Muddle, the Ever-Changing*. The message of 4 is the one of W58 14 (*Gyruda*).

**5. "You may pay ... If you do, create a token that's a copy".** *Flameshadow Conjuring*, *Minion Reflector*, *Bramble Sovereign* and *Riku of Two Reflections*, with nine creatures with riot, eleven with unleash, *Shapeshifter* and *Phyrexian Processor* (with *Replication Specialist*). Only the question for a number stops after a payment. A color, a type, an opponent and devour are right.

## What shows nothing new

- **A permanent that leaves and comes back** (3,935 games in five packs): the stops are the family of W38 05, a choice of objects that is not the first step.
- **Is a question ever lost without a stop?** 6,200 games in three packs, with a card that must ask something in place of the card that an effect moves: only manifested cards enter without a question, and that is right. The same for copies in 3,867 games of two packs: besides 1, 2 and 6 only permanents that *become* a copy are not asked, and that is right.
- **A token and a *Clone* of the same creature** are equal in power, toughness, types, colors and counters (3,810 creatures). The differences come from sunburst and from cards that count tokens.
- **Several copies at once** (*Devastating Onslaught*, *Clone Legion*) with every question answered: right.
- **Moxes in place of the mana pool** in 2,500 landed cases that are right with lands, and **creatures that tap for mana** in 500: each difference comes from the number of artifacts or creatures, or from the choice of the payment.

The cards are in the corpus already, so nothing is promoted by this wave.
