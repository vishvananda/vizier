# Fifth wave of host A (W05)

23 December 2026. Base `9d34800614` (second joint landing with W03 of host B), kit `K05`, tasks `A131` to `A190`. All finished checks were carried over to the kit `K06`.

| | |
|---|---|
| Cards | 720: 714 accepted, 6 parked (4 for the engine, 1 for the grammar, 1 for the test runner) |
| Cases | 1,632, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 1,629 of 1,638 first answers agree. Of the nine differences, five are the result of a die, which nobody can derive, and three are errors of the reader (Waiting in the Weeds, Bone Devourer, Fear of Falling). One was right: Neriv, see below |
| Audit by the lead | 20 accepted cards, chosen at random, with 39 cases, and 5 cards of W04 of host B with 6 cases. The result was predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 42 cards, most of them because a fact was removed after a run. Each one was derived again by hand |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/a/parked/`.

- *Smallpox* (engine): the player view stops with `Graph(IncompleteKnowledge)` at a later choice of the same spell. This is the group of *Primal Command*.
- *Weight Advantage* (engine, 315.5): a conspiracy in the command zone does nothing.
- *Wasp, Shrinking Savior* (engine, 608.2c): two creatures have a power below 0, but only one card is drawn.
- *Abigale, Eloquent First-Year* (engine, 613.7c): the first strike and lifelink counters come after "loses all abilities", but the creature does not have these abilities.
- *Hordewing Skaab* (grammar): the tree draws the damage dealt in place of the number of opponents.
- *Ponder* (test runner): after the answer `ordered [...]` the runner loses the question "you may shuffle", so no script can answer it.

**A wrong fact that the reader found.** *Neriv, Heart of the Storm*: the case expected doubled damage, because the engine counts a permanent of the state block as one that entered this
turn. The rules do not (400.7). The case was repaired, and the brief forbids facts that rest on this property of the test tool.

**Extended after the first reading.** 22 cards had right facts, but a printed part without a proof. They got a further or a stricter case, and a reader predicted the new cases:

- both halves of a list or of "each player": Basandra, Shatter the Sky, Depopulate, Herald of Eternal Dawn, Steel Leaf Paladin, Brightglass Gearhulk, Cursed Monstrosity, Sootstoke Kindler,
  Master of Winds, Baldin, Abyssal Persecutor, Flamescroll Celebrant
- a condition that is false, a bound: Lightning Runner, Steelgaze Griffin, Aurelia, Phyrexian Pegasus, Flying Octobot
- the time or the place of an effect: Otherworldly Journey, Arcanist's Owl, Aven Fateshaper
- a refused case that was refused for another reason: Mtenda Griffin (the player had lost before), Sedris (the wrong ability)

**Known gaps in accepted cards**

- A look at a hand or at the top card changes no fact that a script can state: Sorcerous Sight, Iron Lad, Sigarda, Dewdrop Spy.
- Guul Draz Specter: no case separates the empty hand of the opponent from the empty hand of its controller. The tree has the opponent.
- Limits that the brief does not require, such as "your end step" or the end of a duration, are named in the sentence of the reader and not proved.
- Cards with two faces have no removal control. The reader is the only check that each face is used.
- *Rowdy Research*: the tree counts attacks, the card counts creatures. A probe with two combat phases showed the right cost, so the engine counts creatures.

**A difference of the two boundaries** that is no rules fault: automatic payment taps other lands on `native` than on the player view (Raff Capashen). Both payments are legal, but a script
that states which land is tapped can pass on one boundary only.

**Changes of the tool and the briefs**

- A case is refused if a player has lost before the refused action (`C4-refusal`). A scan of all earlier cases found no other one.
- A new point `later` asks for a proof that a delayed effect waits.
- A point that the engine cannot read does not block a legal partner any more.
- Names of removed facts are shown to the lead.

**Time and tokens.** 61 minutes from the first writer to the last verdict, with six writers and two readers. The writers of W06 started in minute 46. About 10.3 million tokens for the
agents: 7.0 million for the writers with the reworked cards, 3.3 million for the readers.
