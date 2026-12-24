# Seventh wave of host B (W07)

23 December 2026. Base `0bf90b6eea` (W06, with the landing `9021ca1320`), kit `B09`, tasks `B266` to `B323`.

| | |
|---|---|
| Cards | 696: 691 accepted, 5 parked |
| Cases | 1,197, all pass on both boundaries with the project's runner |
| Landing step in check-only mode | 691 cards pass, 0 returned |
| Reader | 1,187 of 1,197 first answers agree. The ten others are in seven cards, and each time the case was right. Two show the result of a die or a coin, which a reader cannot derive from a seed (*Non-Human Cannonball*, *Wild Wurm*). In three the reader missed whose turn comes next or miscounted the turn (*Staunch Crewmate*, *Augur of Bolas*, *Hazezon Tamar*), in one a declined payment (*Ambulatory Edifice*), and in one the numbers of the tokens (*Theoretical Duplication*). |
| Audit by the orchestrator | five or more cards of every task, every reworked card and every card with a changed or removed fact |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/b/parked/`.

- **A reflexive trigger takes no target after an automatic sacrifice** (603.12): *Ruthless Lawbringer*, *Shrapnel Slinger*, *Undercity Eliminator*. Same cause as *General Traag* (W06) and *Cavalier of Night* (host A). With exactly one
  object to sacrifice the engine picks it by itself, and then the target cannot be given. With two it works. The same wording, not ready yet or not written: *Old Man Willow*, *Bolg of the North*, *Dahar Master*, *Tiger-Tribe Hunter*,
  *Surtland Flinger*, *Ziatora*, *Sorin, Imperious Bloodlord*, *The Fugitive Doctor*, three *Wyll* backgrounds.
- **`engine fault: program_evaluation` when a trigger exiles its source a second time** (608.2h, 400.7): *Saltskitter*. Raise the Alarm makes two creatures at once, so there are two triggers. The first one exiles Saltskitter, the second one
  has to resolve without an effect.
- **"Another permanent you control becomes the target of a spell or ability an opponent controls" never triggers** (603.2): *Cloud Cover*. "**A** permanent you control ... an opponent controls" triggers, and "**another** permanent you control ...
  a spell or ability" triggers too. Only both together are silent.

**For host A, no parked card**

- 705.2: a single "flip a coin. If you lose the flip" never asks the player to call heads or tails (*Wild Wurm*); "flip a coin until you lose a flip" asks for each call (*Crazed Firecat*). The odds are the same, so the cases are right.
- *Sarinth Steelseeker*: "If it's a land card, you may reveal it". With a nonland on top the engine still asks this question. The answer changes nothing.
- `engine fault: event_apply` when a token would enter attacking under a player who is not attacking (506.3b). Seen again, only with a changed text (*General Kreat*).

**Extended after the first reading or by a scan.** Twenty-two short lists of cards had right facts, but a printed part without a proof. They got a further or a stricter case, and those that had been read were read again.
`scn check` of the next kits asks for these parts itself: "you control" of a choice on resolution, the kind in a condition, and the words that narrow a trigger ("a legendary creature", "a creature token", "a spell with {X} in its mana
cost", "a spell that targets this creature", "your next upkeep", "the number of Dragons you control", "leaves your graveyard"). A scan of W00 to W06 for these words found about a hundred older paragraphs that never show them. They go to the last wave.

**Checks of the whole wave.** All cases that can be reordered pass with their permanents in reverse order, except the parked ones. All cited rule numbers exist.

**Time and tokens.** 147 minutes from the first writer to the last verdict, with at most three writers and one reader. About 12.9 million tokens for the agents: 7.4 million for the first round of
writing, 1.8 million for the reworked cards and 3.7 million for the readers.
