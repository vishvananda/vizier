# Seventeenth wave of host B (W17)

24 December 2026 (UTC). Written on the candidate of batch 33 and run again on the finished landing (`ee96bab0ece`), kit `B22`, tasks `B734` to `B793`. These are the 716 cards of host B that batch 33 admits and that have a support record.

| | |
|---|---|
| Cards | 716: 668 accepted, 48 parked, 0 open |
| Cases | 2,236, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 668 cards pass, 0 returned |
| Reader | 2246 of 2271 first answers agree. The 25 differences are results of dice and coins, amounts that are places in a list, slips that the reader names, and three scripts that were wrong and are rebuilt. No accepted fact contradicts a rule |
| Audit by the orchestrator | every card of every task read by hand, every card with a changed or removed fact (132 facts), 61 cards decided by hand |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`. A file that ends in `__W17` adds cards to a group that an earlier wave opened.

- **A copy of the creature that was sacrificed for the cost** (707.2): *The Ever-Changing 'Dane*, *Cleaver Skaab*.
- **"As you activate this ability"** (608.2b): *Keeper of the Beasts* and *Keeper of the Flame* check the condition again at resolution. *Keeper of the Dead*, *Keeper of the Light* and *Keeper of the Mind* have the same text.
- **`ability_definition`**: *Norin the Wary* (603.2, every spell stops the game), *Arrogant Bloodlord* (509.3a, only when it blocks), *Felothar, Dawn of the Abzan* (603.12).
- **`event_apply`**: *Dance of the Manse* (613.4b, X of 6 with two targets), *Gríma, Saruman's Footman* (608.2c, the cards that were not cast).
- **Another target for a spell, or a copy of it** (115.7, 707.10): *Insidious Will*, *Quicksilver Dragon*.
- **The first draw of a draw step triggers although the text excepts it** (603.2): *Orcish Bowmasters*, *Xyris, the Writhing Storm*.
- **Transforming a modal double-faced permanent does nothing** (712.3, known cause): *Norman Osborn // Green Goblin*, *Bruce Banner // The Incredible Hulk*.
- **A search that can be declined is not asked** (608.2d, known cause): *Iname as One*.
- **A suspended card has no triggers** (603.2): *Pardic Dragon*, *Nihilith*.
- **`program_evaluation`**: *Dead Man's Chest* (603.6c, when the enchanted creature dies, known cause), *Assassin Gauntlet* (608.2, when the enters trigger resolves).
- **One card each**: *Shark Shredder, Killer Clone* (608.2, the card does not enter attacking during the first strike step), *Boromir, Warden of the Tower* (603.4, a free spell is not countered), *Barret, Avalanche Leader* (701.3a, the Equipment is not attached), *Mjölnir, Storm Hammer* (608.2c), *Cadaverous Bloom* (605.3b, the ability cannot be paid), *Time Lord Regeneration* (205.3m, "Time Lord" is one creature type), *River's Grasp* (608.2c), *Mechanical Mobster* (608.2c), *Synchronized Charge* (608.2c), *Quandrix Command* (601.2c, modes 2 and 4 together), *Druid of the Emerald Grove* (608.2c).
- **Only the player view stops**: *Mondrak, Glory Dominus* (two Phyrexian symbols, known cause); with `IncompleteKnowledge` *Scion of the Ur-Dragon*, *Suppression Ray // Orderly Plaza* (native also takes creatures that it did not tap), *Kindred Charge*, *Another Round*, *Fell Beast's Shriek*, *Great Intelligence's Plan*, *Djinn of Wishes*, *Twinflame*. Other stops: *Lantern of Insight* (`InconsistentFact` for the revealed top card), *Blazing Shoal* (118.9, exile a red card instead of paying), *Final Parting* (`InvalidAction` at the choice between the two found cards).
- **Grammar**: *Blatant Thievery* (601.2c, one target for each opponent is read as up to one), *Lae'zel, Vlaakith's Champion* (614.1a, "yourself" is read as any player), *Loaming Shaman* (701.24d, the target player shuffles also without a card), *Welcome to . . . // Jurassic Park* (611.2b, "for as long as you control this Saga" is read as on the battlefield).
- **Limit of the test language**: *Telepathy* (701.20a, a revealed hand is no fact of a check file).

**What the blind reader found.** The reader objected to 44 cards whose scripts had passed on both boundaries. Each got a new case or a repaired script and was confirmed again, was parked, or was decided by hand. The reader found the grammar faults of *Loaming Shaman*, *Lae'zel* and *Welcome to . . .* in this way. The half "or battle" stays unproved on six cards, because no battle card is verified: *Onakke Javelineer*, *Cosmic Hunger*, *Bloodfeather Phoenix*, *Ayara, Widow of the Realm*, *Rankle and Torbran*, *Furnace Reins*.

**For host A, no parked card**

- A "you may" is asked although nothing can be done: *Sutina, Speaker of the Tajuru*, *Caesar, Legion's Emperor*, *The War Games* IV.
- Optional payments without a payment line differ: native pays once, the player view pays the maximum (*Tester of the Tangential*, *Tainted Adversary*, *Intrepid Adversary*, *Leyline Tyrant*).
- An empty `block []` of a player who has no legal block against a flier is refused by the player view only.
- Both players losing at the same time stops with a panic in `query_context.rs`.

**Checks of the whole wave.** The scans for menace, "one or more", "in your graveyard", "under your control", "each opponent" and dice leave no required point open.

**Time and tokens.** 97 minutes from the first script to the last verdict, with five writers and two readers (three for a while). About 16.0 million tokens for the agents: 10.8 million for writing and 5.2 million for reading.
