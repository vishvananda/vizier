# Node throughput for search

Status: active

A search node costs between 0.3 and 3 milliseconds on the Shandalar roster:
the pilot capture spent 3.4 seconds on a 1,500-node decision, and the wide
board of the node bench costs 500 to 850 microseconds a node. A chess engine
visits a node in about a microsecond. The gap is three orders of magnitude,
and this plan is about the first one: a tenfold increase in nodes a second
on real boards, without a second rules engine and without changing what a
search decides.

It is written after [the pilot](bot-learned-search.md#the-pilot-and-its-controls-23-september-2026)
and [the horizon result](bot-learned-search.md#after-the-pilot-faults-the-horizon-and-the-land-drop-23-september-2026),
and it is not the thing that makes the bot strong. The budget ladder ran
backwards -- material did not improve with more nodes -- and the largest
gain measured so far came from completing plies, not from going deeper. What
throughput buys first is data: a tenfold faster search is a tenfold larger
corpus for the same machine, and a hundred thousand games is out of reach at
a game a minute on half of it.

## What a node costs, and why

[The state representation pass](bot-state-representation.md) of 12 and 13
September measured a wide-board node and left this, in microseconds:

| Part | µs | What it does |
| --- | ---: | --- |
| Projection for legal moves | 244 | ability and mana offers 122 (mana offers 93), the rest of the view 65, previews 42 |
| Transposition key | 208 | labels and hashes the whole state: walk 44, signing 41, orders 22, collect 18, ranks 16 |
| Transition | 200 | staging events, the state-based pass, validation on completion |
| Evaluation | 45 | a second projection, for the leaf value |
| Fork | 20 | the copy |

A real node costs more than a bench node because the bench measures one
transition and one projection, and a search node does many. It enumerates
every child decision by executing it to completion, an announcement is
several transitions (cast, target, each source paid, commit), and ordering
the edges settles each announcement's stack. The profile of a real game on
23 September, after the settle memo, spread a searched decision across
`submit_once` 12%, `offers_abilities` 12%, state-based derivation 8%, key
work 12%, forking 6%, and staging 5%: flat at the level of functions,
because the cost is structural.

**The state layout is not what is missing.** The spec's storage rules --
dense identifiers, arenas, bitsets, no per-object `Arc`, invalidation by
the facts a cache reads -- are the chess engine's in spirit, and the fork
already shares what does not change: 17 allocations and 8 to 20
microseconds, about 5% of a node. Make/unmake instead of fork would save at
most that 5% and take on an undo obligation for every derived cache.

**What is missing is incrementality.** A chess engine recomputes almost
nothing per node: its hash is updated by a few XORs a move, its moves come
from a generator that reads the position directly and lazily, and making a
move is minimal bookkeeping. Here the key is recomputed from nothing, the
moves come from the client-facing player projection, every child is
executed whether or not the search visits it, and every transition runs the
authoritative server's full transaction pipeline. The spec's central choice
-- one production model, so a search can never disagree with the rules --
is right and stays; what it lacks is a search-facing performance contract
beside it. Every step below keeps the production rules the only rules.

## Target

Ten times the nodes a second on the Shandalar roster, measured as nodes a
second of a real searched decision, not of a bench transition, with:

- **the same decisions.** Budgets are counted in nodes, so a game with a
  turn cap is deterministic. A step that must not change play replays the
  golden games -- the exact decision sequence and leaf-evaluation count --
  and a step that is allowed to change play says so and earns an arena.
- **the same rules.** Every transition still goes through production.
  Anything cached or skipped in search has a verification mode that
  recomputes and compares, as the spec already requires of risky caches.

## Tools

What exists and is used throughout:

- `search_node_bench` (`--features compiler`) on the puzzle boards `t21`,
  `t23`, `t25`, `t26`, `wide` and `lord`: the loop, seconds a run.
- `bot_learn profile DECK DECK` with `--features runtime-profiling`, into
  its own target directory: spans by self time per searched decision on a
  real game.
- Golden traces: five fixed games (three six-turn, centaur-shaman to turn
  twelve, conjurer to turn ten) whose decision sequence and evaluation count
  a behaviour-preserving step must reproduce exactly.
- `replay_fault`, `diagnostic_timeline` and the fault recorder, for anything
  a faster path breaks.

## Step 0: measure a real node

A day or two, before any change. The bench measures a transition; the
search pays for a node, and the difference is what the plan is aimed at.
Add counters to the profiling build, per searched decision and per visited
node:

- **Transitions and projections per visited node**, split by cause:
  enumerating children, completing announcements, ordering edges, settling,
  evaluating.
- **Children built and never visited**: edges enumerated with a position
  that alpha-beta cut off, or that the node budget never reached.
- **Keys computed per node**, and how many were computed for a position
  whose parent's key was known.
- **The same split in microseconds**, from the existing spans.

On three boards: the bench's `wide`, and two real positions saved from the
pilot -- a busy main phase (centaur-shaman against cleric, where a decision
took 5 seconds) and a combat-heavy one -- stored as fixtures so every later
step is measured on the same positions.

Output: a table in this document of where a real node's time goes, and a
prediction for each step below in microseconds, before it is built. A step
whose prediction is small moves down the list.

### What it measured, 23 September 2026

The counters are `state::search_profile`: the search names what it is doing
(expanding the edge it chose, enumerating a node's decisions, settling an
announcement to order them, computing a key, evaluating) and the engine
counts its transitions, projections and keys under that activity, with time
charged exclusively. `bot_learn profile` prints the table for a real game.
`bot_learn profile-position STATE.pb` prints it for one search from a
position saved with `VIZIER_LEARN_POSITIONS=DIR`. Three such positions are
kept in `fixtures/search-nodes/`: two busy main phases (centaur-shaman
against cleric on turn 10, 14 permanents; conjurer against sorcerer on turn
9) and a declare-attackers step with 20 permanents on the battlefield, where
6,000 nodes did not finish one ply.

A real game, centaur-shaman against cleric to turn 12 at 2,000 nodes a
search (66,110 nodes over 63 searches, profiled): **525 µs a node**.

| Activity | µs | Share | Transitions | Projections | Keys |
| --- | ---: | ---: | ---: | ---: | ---: |
| expanding the chosen edge | 222 | 42% | 1.52 | 1.43 | |
| computing the table key | 128 | 24% | | | 0.75 |
| enumerating decisions | 103 | 20% | 0.96 | 0.76 | |
| settling announcements to order them | 40 | 8% | 0.30 | 0.40 | |
| the search itself, evaluating, ordering | 33 | 6% | | 0.24 | |

By function the same node is about a quarter projections (47 µs each,
2.6 a node), a quarter transitions, a quarter keys (170 µs each) and a
quarter everything else. An expansion is a transition and a projection per
forced step, since finding that the opponent can only pass means asking for
its moves.

What the counters say about the plan's steps:

- **Children built and never visited are few.** 0.04 a node in the real
  game (14% of the edges executed at enumeration), 0.03 and 0.05 on the
  centaur-shaman positions. The exception is the conjurer position: 1.9 a
  node, 92% of those executed, because it holds several castable spells
  and the enumeration executes each to its end. Step 1 is predicted at
  about 2% of a real node and moves down.
- **Most of a search is work the game has already done.** 62% of
  enumerations, 63% of expansions and 64% of table keys repeat, by
  transposition key, one the same game computed before; 23 to 27% repeat
  one the same search did, since iterative deepening reads the last
  iteration's tree again. The settled memo already reads back what an
  announcement settles to. The same memo, extended to what a position
  enumerates and what key an edge reaches, is predicted at up to 35% of a
  real node: 64% of the key's share and 62% of the enumeration's.
- **Keeping the tree is not the way to read it back.** Keeping every child
  a search builds, so the next iteration finds it, saved 8 to 9% on the
  main-phase positions and cost 7% on the attack, and a 2,000-node search
  grew from 36 MB to between 370 and 625 MB: a position holds its
  projection and its enumerated children, a few hundred kilobytes. What
  repeats has to be kept as the small facts a position yields, not as the
  positions.

The order becomes: the game-wide memo (a new step, [Step 1a](#step-1a-read-back-what-the-game-computed)),
then the key (Step 2), then moves from the state (Step 3), then the lean
transaction (Step 4); lazy children only for positions like the conjurer's.

| Board | Nodes | µs a node, before | after |
| --- | ---: | ---: | ---: |
| real game (profiled), centaur-shaman–cleric to turn 12 | 2,000 a search | 525 | 441 (Step 1a) |
| `centaur-cleric-attack` | 2,000 | 456 | 464 |
| `centaur-cleric-main` | 2,000 | 764 | 748 |
| `conjurer-sorcerer-main` | 2,000 | 1,479 | 1,412 |
| bench `wide` | 2,446 | 321 | 269 |

## Step 1a: read back what the game computed

Facts a position yields, filed in the memo that already held what an
announcement settles to (`bot_search::SearchMemo`, one a game), under the
transposition key the table computes anyway.

- **The key an edge reaches**, done: the parent's key and the decision give
  the child's key without labelling the child's state.
- **What a position enumerates**, not done; see below.

Two things the key's definition does not say had to be learned first, each
from the verification mode failing:

- **A key is not the same whatever the route while a command is in
  flight.** The suspended command's cursor is hashed into the key and
  records the command that opened it. Such a child is not filed.
- **One decision can mean two cards under one key.** Handles are ordered by
  what a player sees of a card, with ties broken by allocation order, so
  two positions under one key can bind a handle to two cards the rules
  tell apart. The memo files a key under the parent's key *and* a hash of
  what its handles name.

And one it does say, which makes exact checking impossible: the labels
under-merge by design -- ties keep allocation order, and counters are
ranked among values the rules never read -- so one position reached by two
routes can carry two keys, and a key read back can be the other route's.
That only lets the table find a transposition it would have missed. The
verification mode (unit tests, and the `search-verification` feature)
therefore checks what the rules make of a position rather than its key: a
witness of whose move it is, the step, the stack, the actor's progress and
the number of legal actions is filed under every key computed, and every
position under that key, computed or read back, must agree with it. That
is also a standing check of the key itself.

Result, 23 September 2026: keys fall from 0.75 to 0.29 a node on the real
game, and a node from 525 to 441 µs (profiled). Unprofiled, the golden
centaur-shaman game to turn 12 at 6,000 nodes searches in 57.5 s against
68.2 s (1.19x), and bench `wide` in 269 µs a node against 321. The single
searches of the fixtures gain little (2 to 5%), since what repeats is
mostly the last search's tree. The five golden games make every decision
they made before and pass verification; one, conjurer against sorcerer,
evaluates 26,315 leaves instead of 26,350, from the transpositions the
table now finds.

Filing keys under the parent's key and its *layout* -- which slot carries
each label, a by-product of the labelling -- was tried as a way to make the
check exact, and it is not enough: verification still failed on the same
edge, between two parents with one key and one layout. What is left
between them is what the key drops by design -- cursors, and the raw values
of the counters it ranks -- and a transition that adds a counter can rank
it differently in the two children. A child's key is not a function of its
parent's key and the decision until the key's ranks are.

**What a position enumerates** would save more of the enumeration's 20%,
but the decisions it holds name the enumerated position's own handles, so
it needs that position's handle bindings in its key, and those come from
the projection that is most of what it would save. Making handles
canonical -- ties broken by the key's signatures rather than allocation
order -- would make every such fact keyable by the position's key alone,
and is the prerequisite for this and for any lazier node.

## Step 1: build a child only when it is visited

Today enumerating a node's decisions executes every one to completion and
keeps the resulting positions on the edges. Alpha-beta with the transposition
table's best move first visits a fraction of them.

Change: enumeration produces decisions without positions wherever it can
tell a decision is complete without executing it (the announcement walk
still has to execute to learn what a prompt offers, so this is about the
last step and the siblings, not the walk), and `fork_after` executes a
decision the first time the search descends into it. Edge ordering needs
the settled progress of announcing edges; it keeps the memo, and orders
unexecuted edges by a cheap static key until visited.

Checks: golden traces must match, and move ordering changes are exactly
what could break them. If ordering has to change, this becomes a
behaviour-changing step with an arena.

Expected: proportional to the unvisited fraction Step 0 measures. With good
ordering that fraction is large; 2x to 4x on busy boards is plausible.

## Step 2: an incremental position key

The key walks, labels, sorts and signs the whole state at every node, 208
microseconds of a wide node. It has to be canonical -- two routes to one
position give one key -- which is why it labels from nothing.

Change: maintain the key alongside the state. Each event updates the parts
of the key its facts touch (a Zobrist-style sum of per-entity digests,
labelled so the order of events does not matter), and the labels are
carried from the parent node rather than recomputed; the state
representation plan already named "labels from the previous node's labels"
as the next cut and it was not taken.

Checks: a verification mode that recomputes the key from nothing at every
node and compares, run in the fast tests and in a short capture; golden
traces match, since the key only labels positions.

Expected: most of the key's share, 30 to 40% of a bench node.

## Step 3: generate moves from the state

The search asks for legal moves by building the acting player's full view
-- labels, previews, payment plans for every ability -- and then reading a
small part of it. Mana offers alone are 93 microseconds of a wide node.

Change: a move generator over engine state that produces exactly the
decisions the search enumerates, with the production validators as the
authority on legality. The first cut is the offers the search reads most:
castable spells, activatable abilities, land plays and mana sources; the
player view stays for everything the client needs.

Checks: a comparison mode that asks both the generator and the projection
at every node and requires identical decision sets, run across the golden
games and a short capture before the projection path is retired from
search; golden traces match.

Expected: most of the projection's share, 30 to 40% of a bench node,
compounding with Step 1 since every visited child also enumerates.

## Step 4: a lean transaction for search

Every search transition runs the authoritative pipeline: staging, the
state-based fixpoint, trigger collection, and whole-state validation on
commit, built for a server that must never commit a bad state. The rules
parts are the rules and stay. The validation is a safety net whose job, in
search, the verification modes already do.

Change: an execution mode for search that skips whole-state validation and
index verification on commit, keeps every rules step, and runs full
validation in the tests, in a sampled fraction of capture games, and in
every replay. The engine already distinguishes checked and production
modes; this extends the distinction to search.

Checks: the fault recorder and a sampled-validation capture must find no
state that full validation refuses; golden traces match.

Expected: the validation's share of a transition, to be measured in Step 0.

Found already done: a search engine runs in `ExecutionMode::Search`, whose
transaction is disposable -- no whole-state validation on commit, no undo
record, no canonical hash, no hash in the in-flight fence -- while every
event precondition, arena identity and state-based action stays. What is
left of a transition's 50 µs is rules work.

## Step 5: coarser moves, and passes that need no search

Behaviour-changing, so last, and each part needs its own arena.

- **An announcement with its payment chosen automatically is one move**,
  and payment branches only where the choice of source matters (keeping a
  colour open, a source with a drawback). This is the largest cut in how
  many nodes a decision needs, from the argentum review: their search
  treats cast, target and auto-pay as one edge.
- **A priority window that cannot matter is passed without enumerating
  moves.** A single legal decision already skips the search; this extends
  it to windows decided from the state alone -- no instant, no activatable
  ability that does anything now.

Checks: arena against the current search at equal node budgets and at equal
time, and the puzzle sweep.

## Step 6: more cores

Not nodes a second but nodes a decision. The native harness can search
sampled worlds or root moves on separate threads, and the capture already
parallelizes across games; within a decision this matters for the browser
opponent, which has a deadline. Measured last, since it multiplies whatever
the steps above leave.

## Not in this plan

**A second, fast simulator** -- the chess engine's bitboards -- for the
common cases (lands, vanilla and keyword creatures, combat, burn), falling
back to the production engine for anything else, with differential tests
on self-play traces holding the two together. That is where a hundredfold
would come from. It is weeks of work and a second implementation of the
rules this program has spent its fault-hunting on, and it pays only once an
evaluator can use the depth. Revisit when the steps above are done and a
learned evaluator beats material.

## Where the plan stands, 23 September 2026

Measured on the real game after Step 1a (441 µs a node, profiled), each
remaining step's prediction against the exit rule, a tenth of a node:

| Step | Prediction | Why |
| --- | ---: | --- |
| 1, lazy children | about 2% | 0.04 children a node executed and never taken |
| 2, incremental key | about 7% | the key is now 0.29 a node, 50 µs of 441; carrying labels from the parent saves the signing and ordering of what did not change, perhaps two thirds of it |
| 3, moves from the state | about 5% | the offers already come from engine state; what a generator could skip is the full offers of the 28% of checked positions never enumerated. The rest of the view is read by the evaluator and by handle binding |
| 4, lean transaction | 0 | already the search's execution mode |

Every one is below a tenth, so the plan stops here at 1.19x on the real
game, against its target of ten. Step 5 changes play and waits for the
arena budget to measure it.

What the measurement said would move the number instead:

- **Most of a search repeats the game's earlier work**: 63% of expansions,
  62% of enumerations. Reading that back exactly is the next section.
- **Fewer nodes per decision** (Step 5): one move for a cast with its
  payment chosen, and passes decided without enumerating.
- **A second, fast simulator** (below): still the only route to a
  hundredfold.

## Reusing earlier work exactly, 23 September 2026

A search position is now built only when something needs it. The game's
memo files, under each key: whose move it is, whether the game is over
and who won, whether a horizon may stop there, the actions offered under
each bound, where each decision leads (the key, with the work and horizon
cost), and the leaf value by evaluator. A child reached by a decision the
memo has seen taken from the same key starts unbuilt and answers from the
memo. It is built, by taking the decision from its parent, only for a
question the memo cannot answer: a leaf the memo has no value for, or a
decision it has not seen. A leaf computes its key to file its value when
its search shares a game's memo, which costs a key once and saves
building the leaf, and every position above it, every time after.

This needed facts that are exact, and two things stood in the way. The
verification mode, which computes every fact read back and requires it
equal, found both:

- **The key merged mana pools in different orders.** The rules key read
  the pool as a multiset, but a payment spends floating mana in pool
  order. Two parents under one key -- Blue floating from two Islands of
  different ages, in either order -- left different mana after the same
  payment. That is the key merging positions the rules tell apart. The pool
  is now keyed in order, and a source's place in the pool is part of its
  label's signature, so two identical sources floating mana in either order
  are still one position. A new test requires positions under one key to
  offer the same continuations after either order. Separately, the payment
  itself spent floating mana in pool order rather than as the payer chose;
  that is since fixed, see [floating mana payment](floating-mana-payment.md),
  and the pool stays keyed in order because a payment now names floating
  mana by its place there.
- **Handles broke ties by allocation order.** Two positions under one key
  could give one handle to two cards the rules tell apart. Ties between
  permanents are now broken by when each entered the battlefield, which is
  public and which the key keeps as an order. A key and a decision now name
  one successor, and a test requires it of every position under one key.

Neither changed play measurably. Twenty games across the roster to turn 6,
and the five golden games, make every decision they made at Step 0. Six of
the 25 evaluate slightly different numbers of leaves (from 1,032 against
1,033 up to 10,373 against 9,956), from the positions the pool key no
longer merges. With no decision different, there is nothing for an arena
to measure.

Result: on the real game the profile falls from 441 µs a node (Step 1a) to
307, with the same evaluations. Unprofiled, the golden centaur-shaman game
to turn 12 searches in 40.3 s against 69.5 s at Step 0 (1.7x), and
conjurer against sorcerer to turn 10 in 43.1 s against 99.9 s (2.3x),
with several games sharing the machine. A single search from an empty memo
-- the fixtures, and the browser opponent's one search a decision -- is
within 2 to 4% of before, since what it could read back is only its own
earlier iterations. A game's peak memory rises from 64 MB to 127 MB for the
memo.

| Board | µs a node, Step 0 | Step 1a | exact reuse |
| --- | ---: | ---: | ---: |
| real game (profiled), centaur-shaman–cleric to turn 12 | 525 | 441 | 307 |
| `centaur-cleric-attack`, one search | 456 | 464 | 474 |
| `centaur-cleric-main`, one search | 764 | 748 | 775 |
| `conjurer-sorcerer-main`, one search | 1,479 | 1,412 | 1,349 |

What is left of a real node (307 µs): 29% expanding decisions the memo has
not seen, 16% building positions for enumerations and leaves it has not
seen, 15% keys, 14% enumerating, 14% settling announcements to order new
edges, 11% evaluating. That work is now mostly new work, so the next
multiple is fewer nodes a decision (Step 5) or cheaper new ones.

## Order and exits

Step 0, then Steps 2 and 1 (the key is contained and certain; lazy children
depend on the counters), then 3, then 4. After each: the node bench on the
three boards, a real-game profile, the golden traces, the gates, and one
line in this document with the before and after. Stop at tenfold, or when
the next step's prediction is below a tenth of a node, and move to Step 5
only with the arena budget to measure it.
