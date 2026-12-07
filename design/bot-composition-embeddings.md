# Composition embeddings, and what may be asked of them

Status: active

22 September 2026

The [composition plan](bot-composition-learning.md) describes what a deck
embedding should contain, down to the knowledge state of each zone. This is
the strategy for building one: what to build first, what each step has to
prove, and the one constraint the learned-search measurements impose on the
whole idea. It exists because the composition plan's representation is
ambitious and the
[learned-search record](bot-learned-search.md) is not encouraging, and the
two should meet before code is written rather than after.

## The constraint the measurements impose

A leaf value is not asked what a position is worth. It is asked to order the
positions the candidate decisions reach. That distinction has now cost this
program four generations, and it bears directly on composition.

**A deck embedding is constant across the decisions at a position.** Whatever
it encodes -- the opponent's archetype, the remaining threats, the posterior
over a hidden hand -- it is the same vector for every candidate the search is
choosing between at one decision. Added to a leaf value, it shifts every
sibling by the same amount and changes no ordering at all.

This is not a prediction. It is what the record already shows, three times:

| | measured |
| --- | --- |
| Generation one's largest weights were card identities | played 0.022 |
| Dropping the four identity families | loss worse, play better, identity stayed out |
| The residual's gain was *entirely* deck recognition | 0.6066 against the base's 0.6513, and 0.403 in the arena |

The third is the sharpest. A correction that could name cards beat its base on
held-out loss; the same correction with identity families dropped lost to it.
Every bit of the gain was knowing which deck it faced, and that knowledge
played worse, because it cannot order a decision.

So the strategy's first commitment is negative and load-bearing:

> A composition embedding must never enter the leaf value as an additive
> term. It enters as a **conditioning signal on terms that already vary
> across candidates**, or it does not enter at all.

Concretely, if `f(s) = w · phi(s)` is the value and `z` the composition
embedding, the admissible form is `w(z) · phi(s)` -- the embedding chooses
how much a board fact is worth -- and the inadmissible one is
`w · phi(s) + v · z`. The first can reorder siblings because `phi` differs
between them. The second provably cannot.

## What varies, and is therefore worth conditioning

Three quantities differ between siblings *and* depend on what the opponent's
deck might hold. These are where composition can pay:

1. **Exposure to an unseen answer.** Attacking with everything and holding a
   blocker differ in how much a removal spell or a trick costs. The
   difference is a property of the candidate; the probability is a property
   of the belief.
2. **The value of holding resources.** How much a card in hand is worth
   depends on whether the opponent is likely to strip it or to race past it.
   Candidates that spend and candidates that hold differ here.
3. **Racing arithmetic.** Whether to trade or to push damage depends on the
   opponent's remaining reach. The
   [unblocked-attack term](bot-learned-search.md#what-the-fixes-were-22-september-2026)
   made the theory see its own damage; the symmetric question -- what can
   still come back -- is a composition question.

Anything that does not differ between candidates belongs in the *policy prior*
or the *root*, not the leaf. Naming which decks are favourable is a matchup
table, and a matchup table is a fine thing that is not a leaf value.

## Sequence

Each step falsifies the next one's premise if it fails, and each has an
instrument that already exists.

### 0. Condition on a deck that is fully known

Before any belief machinery, give the evaluator the opponent's **exact**
decklist, which the Adventure roster already discloses and
[`BotMatchContext`](../crates/vizier-magic/src/bot_search/context.rs) already
carries. Fit `w(z)` with `z` a fixed embedding of the known list.

This is the cheap falsification. If knowing the opponent's deck exactly
cannot be made to improve play, no posterior over a hidden one will, and the
belief work is not worth building. It also isolates the conditioning
mechanism from the belief's error.

*Gate:* a paired arena clear of 0.5 against the unconditioned theory, on the
Shandalar roster. Screen first with the
[tactical benchmark](bot-learned-search.md#a-standard-that-is-not-an-evaluator-21-september-2026)
and a depth-one arena, which are minutes rather than hours.

**The mechanism is built, 22 September 2026.**
[`CompositionSummary`](../crates/vizier-magic/src/bot_search/composition.rs)
carries a **shape** — creature share in thirds against average cost in
thirds, nine of them — and how much **evidence** the shape rests on. No
card identity goes in, deliberately: identity is what every fit reaches
for and what has hurt each of them, and a shape is what transfers to a
list the corpus has never seen.

The evidence dimension is there because **an unknown deck is never
unknown**, and the first version of this got that wrong by folding every
undisclosed opponent into a single bucket. Two things bound an
undisclosed list and the summary now uses both:

| evidence | what the shape is | when |
| --- | --- | --- |
| `Pool` | the legal pool's own shape | nothing of the deck seen |
| `Few` | read from what has shown | one to seven cards |
| `Many` | read from what has shown | eight or more |
| `Disclosed` | the list itself | the list was given |

**Legality is a prior, not an absence of one.** A deck is drawn from the
pinned pack, which is a far smaller thing than "any cards", so a search
that has been told nothing still starts from the pool's shape rather than
from a shrug. **Every card seen sharpens it.** A permanent an opponent
controls, a card in their graveyard, a spell of theirs on the stack — each
is a card of that deck, revealed, and by mid-game a good deal of a list
has shown itself. The encoder reads those from the position at every leaf
and only falls back on the pool when nothing has shown.

Carrying the evidence level rather than only the shape is what lets the
model learn how far to trust it, which is the composition plan's
"posterior-weighted embedding plus uncertainty and pool context" at the
coarsest resolution that can hold it. The pool's shape costs a walk of the
pack, so it is taken once when an evaluator is built and never at a
leaf.

Three families carry it into the schema, and all three are crosses:
`composition-race` against the board's power and the life difference,
`composition-attack` against the power a declaration commits and whether
it is blocked, `composition-hand` against cards held and whose turn it is.
Those are the three quantities named above, and a test asserts the
constraint rather than trusting it: each family leads with the summary and
has more than one part, so a summary can never form a token by itself.
Another asserts that telling the encoder what the opponent plays changes
the composition tokens and leaves every other family byte-identical.

The capture builds one encoder a seat, each told what the *other* seat is
playing, because a single shared encoder would hand both viewers the same
deck. Existing corpora predate all of this and carry none of it; a capture
is what turns the mechanism into data, which is the next step and the
reason this landed before the large corpus rather than after.

### 1. A belief with a standard of its own

Only if step 0 pays. Build the posterior over the hidden remainder, and
measure it against the one ground truth this program has that costs nothing:
**the deck reveals itself as the game proceeds.** Every card drawn, cast or
discarded settles part of what was hidden, so a posterior can be scored
against what was actually there, on games already captured.

That is a genuinely independent standard -- unlike the four offline proxies
that misled -- because the truth is not produced by the model or by a search
built on it. Calibration here is worth having on its own terms even if the
evaluator never consumes it, since the belief is also what the recipient
search samples worlds from.

*Gate:* the posterior beats the prior on held-out games by proper scoring
rule, and beats "the deck is the archetype's average list".

### 2. Condition on the belief

Replace step 0's known `z` with the posterior's summary. The mean is not the
belief, as the composition plan says; the summary must carry uncertainty, and
the conditioning must be allowed to depend on it -- an evaluator that is
confident about a deck should price exposure differently from one that is
guessing.

*Gate:* no worse than step 0 where the deck is disclosed, and better than the
unconditioned theory where it is not.

### 3. Pretraining, if the fit is data-starved

The composition plan's pretraining is the right answer to a specific
diagnosis: the fit has too few games to learn a card encoder from play alone.
That diagnosis should be *made* before the cure is built. The signal is a
step-0 or step-2 fit whose held-out loss improves with corpus size and whose
play does not -- which is what too little data looks like, and is
distinguishable from the ordering failure above.

## What this does not commit to

Not the transformer, not the card encoder, and not the 2M-slot schema. Those
are the composition plan's, and they are all downstream of step 0 paying.
The cheapest honest version of step 0 is a handful of scalar conditioners --
the opponent's creature count, average mana value, removal density --
multiplying existing terms. If that moves an arena, the representation
question becomes interesting. If it does not, a learned encoder over the same
information is unlikely to, and the record says to find that out for the
price of an afternoon rather than a quarter.
