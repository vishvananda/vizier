# Forty-seventh wave of host B (W47)

27 December 2026 (UTC). Base: the preview branch with Landings 35 to 46 (`2565023590d`), kit `B51`, tasks `B1282`, `B1283` and `R044`.

| | |
|---|---|
| Cards | 18 accepted, 24 parked, of 42 |
| Where they come from | the 7 cards of the preview that had no scenario (5 accepted), 20 parked cards whose old script looked like a wrong form (4 accepted), and 15 parked cards whose failing case passes now (9 accepted) |
| Cases | 171, all pass on both boundaries |
| Reader | 171 of 171 first answers agree. The reader asked for one more case (*Overencumbered*: with four artifacts three mana are too little); two gaps that the reader named are closed too |
| Read by the orchestrator | every case |
| Logged changes of facts after a run | 8, each with its rule |
| Cards decided by the orchestrator | 3, each with a written reason |
| Faults found | 6, each with its smallest case in `faults/` |

**Two cards have no support record: *Yahenni, Slayer* and *Paradox Kraken*.** Their lines are in `promote-without-record.txt`, the other 16 cards are in `promote.txt`.

**Faults.** The files in `faults/` are no part of the corpus. They fail now, on purpose: each `.check` says what the rules say.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | B and C are attacked, B leaves the game, and C, who has no creature, declares no blocks | 509.1, 800.4a | player view only, refuses it | C has an untapped creature; only C was attacked; B left before the attack. With B at 0 life it fails too. The preview of Landings 30 to 40 asked C under the name of B |
| 02 | The cards that Malignant Growth gives are drawn by the player with Notion Thief, and the damage follows the draws of the other player | 614.6, 121.2 | wrong result | Malignant Growth without Notion Thief. The same case passed on the preview of Landings 30 to 40 |
| 03 | The third and fourth modes target one creature, which returns and is then copied from its last information | 608.2h, 707.2 | wrong result | the fourth mode alone; all five modes with two different objects |
| 04 | Arachne returned by Cloudshift chooses an opponent and a card type again | 614.12a, 400.7 | stops: `invalid_in_flight_cursor` | Arachne cast from the hand; returned by Zombify; copied by Spark Double; Cloudshift on Painter's Servant, which asks one question. Ephemerate and Restoration Angel stop too |
| 05 | B takes a creature of A for the turn and leaves the game, and A attacks with it by the haste that the spell gave | 800.4a, 702.10b, 302.6 | refuses it | the same with Fervor, with haste from another spell, and when Homeward Path returns the creature; the bonus of Malevolent Whispers stays when its player leaves. Blind with Anger fails too |
| 06 | Malfegor discards one card and the opponent sacrifices one of two creatures | 603.6a, 701.9a, 701.21a | player view only, stops: `IncompleteKnowledge` | the opponent has as many creatures as cards were discarded, or fewer. Forbidden Ritual stops the same way at its second sacrifice |

**Numbers 1 and 2 are new in this preview.** Number 1 comes from an ordinary game with three players. In the preview before this one, the player view asked for the block of the player who had left, and refused the block of C as well; now the engine asks C, and the player view still refuses.

**Number 5 comes from the random combats.** Only the haste of the spell that took the creature ends. The haste of another spell stays, and so does the bonus of *Malevolent Whispers*.

**Parked: 24 cards, and all of them are on a parked list already.** The reasons were tested again on the new engine:

| Card | What goes wrong now | Kind |
|---|---|---|
| Malfegor; Forbidden Ritual | fault 6: a sacrifice choice after an earlier change of zones in the same resolution. The other cases of both cards pass | engine, player view |
| Namazu Trader; Undercity Scavenger | "you may sacrifice another creature. If you do": the player view stops at that question. The engine takes the sacrifice, asks for the surveil or the scry, and refuses each answer (`no_pending_command`) | engine, both |
| Summon: Magus Sisters; Umaro, Raging Yeti | "choose one at random" where the mode has a target: the target is never asked, and the game cannot go on. A random mode without a target works | engine, both |
| Abzan Charm | the third mode, two counters on one or two targets: the division is refused. *Synchronized Charge*, the same without modes, works | engine, both |
| Untimely Malfunction; Hydroelectric Specimen | a new target for a spell: each answer is refused. *Imp's Mischief* works | engine, both |
| Melek, Reforged Researcher | *Withdrawn: no fault.* In the scripts the graveyard was empty, so *Melek* was 0/0 and had died. With one instant or sorcery card there the discount works in each turn | |
| Multiversal Passage | a land that is played and asks for a basic land type: no source is right for the answer. *Eclipsed Realms* asks and takes its answer | engine, both |
| Regal Behemoth | the additional mana is only of the color of the land while a spell is paid. When the land is tapped before the cast, each color works | engine, both |
| Lord of the Forsaken | "Pay 1 life: Add {C}" can be used once in a payment, not twice | engine, both |
| Lost in Memories | flashback that an ability of an Aura gives does not arrive (`not_in_hand`). *Snapcaster Mage* works | engine, both |
| The Ever-Changing 'Dane | becomes no copy of the sacrificed creature | engine, both |
| Mishra's Command | "may discard up to X" is read as "may discard X" | grammar |
| Eclipsed Realms | "a spell of the chosen type" is read as "a creature spell of the chosen type": the mana does not pay *Tarfire* | grammar |
| Titans' Nest | "one or more colors" is read as "more than one color" | grammar |
| Keeper of the Lens, Lens of Clarity, Field of Dreams, Telepathy | no fact shows that a player may look at a card | harness |
| Imperial Mask; Pious Kitsune | no teams in the script language; *Eight-and-a-Half-Tails* has not landed | harness |

**`forms/`: 12 files of `faults/` of W34 to W43, corrected.** The repaired engine asks another question than my file answered, and all 12 pass on both boundaries now. They keep the number of the wave that they come from. In number 1 of W37 one fact was wrong and is corrected.

**A case of W41 is corrected:** *Lotus Vale* four at once. The second list of numbers counts only what is still offered.

**The older cases ran again.** All 2,860 cases of W38 to W46 ran on the new base: three failed, which are the numbers 1 and 2 and the case of *Lotus Vale*.

46 cards are on the parked list of host B now, in 33 files.
