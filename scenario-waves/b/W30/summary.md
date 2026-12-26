# Thirtieth wave of host B (W30)

26 December 2026 (UTC). Base: the preview branch with Landings 24 to 33 (`cdc3e63f953`), kit `B39`, tasks `B1139` to `B1149`.

| | |
|---|---|
| Cards | 115 accepted, 6 parked, of 121 |
| Where they come from | the new cards of Landings 27 to 33, first half |
| Cases | 985 new ones, all pass on both boundaries |
| Reader | 991 of 996 first answers agree. The other five were one coin flip and the same slip in four cases of one card (how often a library is searched and shuffled); the writer was right each time |
| Read by the orchestrator | 20 random cards (seed 30): 20 right, 0 wrong, 0 empty. Also every changed case of the cards that it decided |
| Logged changes of facts after a run | 36, each with its rule |
| Cards decided by the orchestrator | 19, each with a written reason |

**The wave needs Landings 27 to 33.** Every card is new in one of them. No case uses a parked card or another card of this wave as a helper, so a card that is held back stops only itself.

**Parked.**

| Card | What goes wrong | Kind |
|---|---|---|
| Foul-Tongue Invocation, Draconic Roar, Silumgar's Scorn | "or controlled a Dragon as you cast this spell" also counts a Dragon of the opponent. The filter of the program has no "controlled by you". Repaired for the next preview | engine, both |
| Porcuparrot | a second mutation *under* a creature that has already mutated stops with `event_apply`; the player view stops right after the merge. On top it works | engine, both |
| Selective Adaptation | "a card with flying, a card with first strike, and so on" is read as "up to twelve", so an empty choice is legal | grammar, both |
| Green Sun's Twilight | the known fault #135: the chosen cards go to one place, all the same way | grammar, both |

**An activation cost "X or Y" is right.** *Tidal Control*, *Gavel of the Righteous* and *Bloodthorn Flail* were reported as a fault with the last wave, and that was wrong: each half of the cost is an ability of its own, with its own number. All three are accepted now.

**One gap that nobody can close yet.** *Hand of Vecna* counts for a creature named Vecna. No supported card makes one, because *The Book of Vile Darkness* is not supported. The cases show the text without it.

**What the blind readers found.** They objected to these cards, which had passed on both boundaries and the check of the tool. All have new cases now, and were read again:

- *Close Encounter*: the case for "its power before it left" counted the power while the creature was still there. The same error was in *Monstrous Emergence*. An engine that uses the power zero of a creature that is gone would have passed.
- *Grenzo's Rebuttal*: a player without a land or a creature to choose was missing. *Slaughter the Strong*: only the caster had to choose.
- *Founding the Third Path*: a card of mana value 0 and the last chapter. *Monk Class*: a spell cast before the level was reached, and the next turn.
- *Plargg, Dean of Chaos*: the back face counts tapped creatures. *Skyshroud Cutter*: a land that is no Forest. *Armored Transport*: damage that is no combat damage. *Helm of Kaldra*: the token attacks in the turn in which it is made.
- *Key to the Side-Door*: the one refused case for "legendary" had two reasons. Now one case has a legendary permanent and a card that is not (*Leyline of Singularity*), and one a legendary card and a token that is not (*Double Major*).

The orchestrator closed more gaps after its own checks:

- *Mythos of Snapdax*, *Tragic Arrogance*, *Slaughter the Strong* and *Grenzo's Rebuttal* have a case with an indestructible permanent now, which tells "sacrifice" and "destroy" apart.
- *Skrelv, Defector Mite*: only green had been chosen. *Codie, Vociferous Codex*: the trigger ends with the turn. *Detection Tower*: the effect ends with the turn. *Gond Gate*: the other order of the two lands. *Elemental Appeal*: the exile without the kicker.
- 41 cases used a parked card or another new card as a helper, for example *Bloodthorn Flail* as the Equipment of both *Nahiri* cards. They pass in the kit, but would fail in a landing without that card. They use published cards now, with the same facts, and were read again.

157 cards are on the parked list now.
