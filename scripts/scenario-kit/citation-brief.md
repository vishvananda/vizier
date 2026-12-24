# Does this test prove this feature?

You read tests of a rules engine for Magic: The Gathering. Each entry of your
list names one **feature** (a node of the card's syntax tree, such as
`keyword:Lifelink`, `changes:RequireCombat` or `action:Sacrifice`) and one test
**case**: the cards with their Oracle text, the starting state, the actions and,
after `---`, the facts that must hold at the end.

For each entry answer: **would this test fail if the engine ignored the
feature or did it wrong?**

- `yes`: with the feature missing or wrong, at least one stated fact would be
  different, or an action would be impossible that the test performs.
- `weak`: the feature is on a card in the test, but the test would also pass
  with an engine that ignores it. For example: only its absence is shown
  (lifelink is removed and no life is gained); a rule that forbids or requires
  something is present, but no action is refused or forced; an attack that
  "must" be made is also made by choice; an `illegal` action that would be
  refused for another reason too.
- `no`: the feature does not take part in the test at all.

A feature in the group `action:` is the action that a rule, trigger or cost of
the card speaks about.

Judge only from the list and the rules of the game. Do not run anything, do not
read other files of the project, and do not look for other verdicts. Say `yes`
only when you can name the fact that would change.

Write one line for each entry to your verdict file, tab separated: the number
of the entry, the verdict, and a reason of at most 15 words that names the fact
(for `yes`) or what makes it weak. End with the counts and the entries where
you were not sure.
