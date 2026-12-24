# Nineteenth wave of host B (W19)

24 December 2026 (UTC). Base: W18 on `ee96bab0ece` (batch 33), kit `B24`, tasks `B794` to `B825`. These are the older cards of host B with a verified case from before the scenario kit, for which at least one printed part had no proof.

| | |
|---|---|
| Cards | 380, all accepted, none parked |
| Cases | 1,335 new ones, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 380 cards pass, 0 returned |
| Reader | 1344 of 1347 first answers agree. The three differences are slips of the reader: the number of a turn, and one legal block |
| Audit by the orchestrator | every card of every task read by hand, every card with a changed or removed fact (49 facts), 18 cards decided by hand |

**The cards.** The new cases have names of their own. The old cases are not changed and stay in the tree. Apart from the points under "Not shown", each card now has a proof for every printed paragraph, mode and amount, and for every limit that the depth rule asks for.

**What the blind reader found.** The reader objected to 15 cards whose scripts had passed on both boundaries. The most useful objection: *Seize the Soul* showed "nonwhite" with White Knight, and the refusal came from its protection from black. (An earlier form of this summary also named Black Knight. That was wrong: it has protection from white, and a black spell is refused for "nonblack".) A scan of the whole wave found no second case of this kind. *Vodalian Knights* and *Pirate Ship* were sacrificed without any land, so "no lands" would have passed in place of "no Islands"; *Island Fish Jasconius* had the same gap and is repaired too. *Rock Hydra* showed a shield of 1 that a shield of 2 would have passed as well.

**Not shown.** The rows of `wave.jsonl` name each of these points with its reason.

- The rule that a card is removed from the deck when nobody plays for ante: *Jeweled Bird*, *Bronze Tablet*.
- The search exactly at its limit: *Cateran Enforcer* finds a Mercenary with mana value exactly 4, *Defiant Falcon* does not find a Rebel with mana value 4. The kit had no such card for a script.
- A revealed card is no fact of a check file: "players play with their hands revealed" of *Zur's Weirding*, "play with the top card of your library revealed" of *Garruk's Horde*.
- Parts that change nothing beside another printed part: the first sentence of *Worms of the Earth*, and "other" of *Serra's Guardian* and *Aang, Air Nomad*, who have vigilance themselves.

**Parked list.** This wave does not change it. All parked cards ran again on the final engine of batch 33, and each still has a failing case or waits for a form of the test language.

**Regressions of batch 33, not part of this wave.** Three older cases fail on both boundaries: `set.MSC.cultivate`, `set.HOB.troop-of-ponies` and `set.THB.ashiok-sculptor-of-fears`. The scripts follow the rules and are not changed.

**Time and tokens.** 47 minutes from the first script to the last verdict, with five writers and two readers. About 7.5 million tokens for the agents: 4.9 million for writing and 2.6 million for reading.
