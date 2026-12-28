# Sixtieth wave of host B (W60)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

The surveys until now kept mostly the games that stop. This wave looks for wrong results without a stop: the same game is played in two ways that must end equal, and each final state is held against the state-based actions.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Necrotic Ooze is on the battlefield and Adeline, Resplendent Cathar is in the graveyard, and A casts Shock | 604.3, 113.6a, 613.1f | **the process of the engine ends** on both boundaries (stack overflow) | Prodigal Sorcerer in the graveyard |
| 02 | Purple Worm has two wards (one from Storvald, Frost Giant Jarl), and A pays for neither when Prodigal Sorcerer targets it | 702.21a, 608.2b, 113.7a | player view only, stops: `IncompleteKnowledge`, as soon as the first ward has countered the ability | the same with Shock |
| 03 | B counters the ability of Prodigal Sorcerer with Stifle while the trigger of Rings of Brighthearth waits | 707.10, 113.7a, 608.2h | player view only, stops: `IncompleteKnowledge` | Prodigal Sorcerer dies in response |

**Please take 1 first.** The cards only have to lie there; the next action of any player ends the game for everybody.

## How wide each fault is

**1. Power or toughness that is counted from permanents.** *Necrotic Ooze* asks which cards in the graveyards are creature cards. The engine then works out all characteristics of each card, also its power. That power counts permanents, so it needs *Necrotic Ooze* again, without an end. It does not matter whose graveyard it is. In the pack of *Necrotic Ooze* 13 cards do this: *Adeline, Resplendent Cathar*, *Callaphe, Beloved of the Sea*, *Cultivator Colossus*, *Darksteel Juggernaut*, *Daxos, Blessed by the Sun*, *Freedom Fighter Recruit*, *Queen Allenal of Ruadach*, *Renata, Called to the Hunt*, *Sandman, Shifting Scoundrel*, *Suki, Kyoshi Warrior*, *Treefolk Seedlings*, *Tymaret, Chosen from Death* and *Zurgo's Vanguard*. Cards that count hands, graveyards or life are right. No other permanent of the five packs does it: about 24,000 permanents stood beside such cards in the graveyard, the hand, exile and the library, and once more beside such creatures on the battlefield. *Experiment Kraj*, *Mairsil, the Pretender*, *Skill Borrower*, *Robaran Mercenaries* and *Cairn Wanderer* were tried with every card from which they can borrow.

**2 and 3. A trigger that remembers an ability.** The trigger waits, the ability leaves the stack without resolving, and the view of a player stops at once. This is the cause of W38 02 (two *Interdicts*), and here it comes from an ordinary game. It holds for abilities only; with a spell everything is right. Ward does it (146 creatures of the five packs, tried with *Stifle*), and so do *Frost Titan*, *Kira, Great Glass-Spinner*, *Unsettled Mariner*, *Diffusion Sliver*, *Glyph Keeper*, *Shimmering Glasskite* and *Jetting Glasskite*, and *Illusionist's Bracers* like *Rings of Brighthearth*. Triggers that only say "becomes the target" and do not come back to the ability are right.

## What shows nothing new

- **Names and order turned round.** 47,000 landed cases with the names of the cards in the opposite order of the alphabet and the card lines in the opposite order. The differences come from cards chosen at random, answers that are a number, the order of triggers, and the lands that pay.
- **Final states.** 34,000 landed cases: no creature with lethal damage or toughness 0, no token outside the battlefield, no card in the hand, library or graveyard of a player who does not own it, no planeswalker without loyalty (*Sanctum Lurker* allows it).
- **Borrowed abilities.** 2,890 landed cases of an activated ability, once from the card itself and once from *Necrotic Ooze* or *Mairsil, the Pretender*. The differences come from the power of the host and from other abilities of the card.
- **Copied abilities.** *Lithoform Engine* copies an ability and *Stifle* counters the original (3,000 cases of one pack): only number 3.
- **A counterspell whose target is already gone** (237 games in two packs).
- **One limit.** With 300 tokens the view of a player stops with `WorkBudget`; with 200 it is right. This is a limit and not a fault of a rule, so there is no file.

The cards are in the corpus already, so nothing is promoted by this wave.
