# Fourth wave of host A (W04)

23 December 2026. Base `9d34800614` (second joint landing with W03 of host B), kit `K04`, tasks `A071` to `A130`. All finished checks were carried over to the kit `K05`.

| | |
|---|---|
| Cards | 720: 710 accepted, 10 parked (9 for the engine, 1 without a helper card) |
| Cases | 1,494, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 1,508 of 1,510 first answers agree. The two differences: the result of a die, which nobody can derive (Vegetation Abomination), and an error of the reader (Forth Eorlingas!). No expected fact changed because of them |
| Audit by the lead | 20 accepted cards, chosen at random, with 40 cases, and 5 cards of W03 of host B with 12 cases. The result was predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 33 cards, most of them because a fact was removed after a run. Each one was derived again by hand |

**Parked for the engine, confirmed by hand.** The scripts are in `scenario-waves/a/parked/`.

- *Primal Command*, *Titania's Command*, *Sublime Epiphany*, *Verdant Confluence*: the player view stops with `Graph(IncompleteKnowledge)` when a choice follows another mode of the same
  spell. The native boundary passes. This is the cause that row 23 of the state table names for host B.
- *Fevered Visions* (608.2c): the opponent has four cards after the draw and does not take the 2 damage.
- *Charging Cinderhorn* (508.1, 603.4): "if no creatures attacked this turn" counts only the attackers that are still on the battlefield. An attacker that died does not count.
- *Authority of the Consuls* (614.12): a creature token of the opponent does not enter tapped. This is the known fault of created tokens.
- *Torch Song* (608.2h): damage equal to the counters on the sacrificed source ends with `engine fault: event_apply`, like *Shrine of Burning Rage* of host B.
- *Spinal Embrace* (608.2h): the delayed "sacrifice it, you gain life equal to its toughness" ends with `engine fault: program_evaluation`.

**Parked for the kit:** *Pious Kitsune*. Half of its text needs a creature named Eight-and-a-Half-Tails, and the sources have no such card.

**Extended after the first reading.** 19 cards had right facts, but a printed part without a proof. They got a further or a stricter case, and a reader predicted the new cases:

- a keyword or an ability of a token: Faithful Squire, Swarmyard Massacre, Access Denied, Invisible Woman
- the amount of a payment: Extravagant Spirit, Fettergeist, Phantasmal Sphere, Brambleguard Captain
- a payment that is declined, a condition that is false, a bound: Skyrider Patrol, Feast of the Victorious Dead, Gandalf, Herald of Secret Streams, Afterlife, Purging Scythe, Raphael
- one half of an "or", one step of an effect: Guardian of the Ages, Whip Vine
- a helper card that only the next kit has: Trip Wire (horsemanship), Porcelain Zealot (toxic)

**Known gaps in accepted cards**

- Atraxa's Fall: "battle" as a target has no case, because the kit has no battle card.
- Kookus: the removal control gave no result, because the tool renamed "Keeper of Kookus" too. The readers and the lead checked each part by hand. The tool is repaired for the next kit.
- Limits that the brief does not require, such as "your end step" or the end of a duration, are named in the sentence of the reader and not proved.
- Cards with two faces have no removal control. The reader is the only check that each face is used.

**Changes of the tool and the briefs**

- Cards with a hybrid cost had no removal control. The copy now tries each plain cost.
- The kit takes two helper cards for each printed keyword that no helper has.
- The tool quotes the text of a point that it cannot decide.
- A permanent of the state block counts as "entered this turn", also with `controlled_since`. This is a property of the test tool; the brief says how to avoid it.

**Time and tokens.** 55 minutes from the first writer to the last verdict, with six writers and two readers. About 10.1 million tokens for the agents: 6.9 million for the writers
with the reworked cards, 3.2 million for the readers.
