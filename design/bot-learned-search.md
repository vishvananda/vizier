# Learned evaluation and policy for the search agent

Status: active

18 September 2026. What the two published MTG learning efforts offer this
program, what they do not, and the order in which Vizier could add a
learned value and policy to the search it already has without giving up
the exactness the [search agent plan](bot-search-agent.md) bought.

All five steps below except the policy prior are built, and stages A, B
and C with them. Two runs are recorded: the first lost 2 games to 60,
and the second, after labelling a position by the search rather than by
the game alone, scores 0.383 on an arena that decides 83% of its games
where the first decided 37%. It is still a loss.

Stages A, B and C are done and their gates are met. Stage D has run
once and its generation lost, 0.338 against the generation before it,
while scoring better than it on both corpora: a leaf value is asked to
order decisions rather than to predict outcomes, and the budget that
made the arena decisive made the corpus ambiguous.

No dependency was added and no released artifact, policy or budget
changed: the learned evaluator is selected by a caller and nothing
selects it.

The follow-on [composition-conditioned learning plan](bot-composition-learning.md)
defines shared matchup conditioning, legal-pool and metagame priors, weighted
hidden-card beliefs, and representation pretraining. It supersedes this
document's proposed per-monster weight files as the default specialization
direction; the experiments below remain the baseline and measurement record.

## The two references

[MageZero](https://github.com/WillWroble/MageZero) (Will Wroble, first
public alpha April 2026, MIT) is AlphaZero applied to Magic through a fork
of XMage used as the environment. Its shape:

- **Per-deck agents, not one agent.** "Each deck is treated as a
  self-contained environment that can be mastered independently." The
  stated payoff is competitive play without LLM-scale compute.
- **Sparse hashed features.** Every decision point becomes a binary
  feature vector; a 2M-slot embedding table with Weinberger hashing holds
  an open-ended vocabulary, about 5,000 features touched by a given
  matchup and about 200 active per state, collisions under 0.01%.
  Sub-features pool into parents, so a creature's green tag also feeds a
  battlefield-wide green count.
- **One transformer encoder layer** over those tokens, d_model 512, four
  heads, 30% token dropout, mean pooling, a 256-wide shared trunk, one
  value head and **four policy heads** (own priority, opponent priority,
  targets, binary). Attention replaced a summing EmbeddingBag that
  "destroyed co-occurrence information".
- **PUCT at c=1.0, no Dirichlet noise and no temperature sampling**, the
  author's reasoning being that Magic supplies its own randomness and that
  deeper search was the more stable fix.
- **MuZero-style TD value targets**, y_n = z and y_i = λy_{i+1} +
  (1−λ)h_i at λ between 0.9 and 0.95, described as much more stable than
  terminal-only targets.
- **Results, December 2025.** On UWTempo the minimax bot it bootstrapped
  from won 16% and the learned agent 66%. Against five mono-color
  minimax/greedy bots it averaged 47.9% where the author estimates a human
  at about 61%.
- **Throughput.** About 250 games an hour on 13 CPU threads at a 300
  simulation budget; roughly 150 simulations a second single-threaded, 75
  on eight threads, "limited by heavy heap usage", and about 100 batched
  network inferences a second.

[arXiv:2605.06066](https://arxiv.org/abs/2605.06066), "Causal
Reinforcement Learning for Complex Card Games: A Magic The Gathering
Benchmark" (da Costa Cunha, Liu, French and Mian, University of Western
Australia, 7 May 2026, CC BY 4.0) is a different kind of artifact. It is a
Gymnasium benchmark over a purpose-built simplified Magic simulator, with
a 3,077-dimensional observation, a flat 478-slot masked action space in 16
categories, five Standard archetypes over a 56-card pool, and a
hand-written structural causal model with six parents of a win-probability
node. Its agents are model-free PPO variants: masked PPO, a causal
world-model PPO, and the paper's own CGFA-PPO, which adds per-factor
critic heads indexed by the SCM parents, a state-conditional gate that
blends scalar and factored advantages, and a Pearson calibration loss
against analytically propagated do(·) effects.

**There is no search and no self-play in that paper.** Opponents are fixed
scripts, and the limitations section names that. Its headline numbers, at
two paired seeds, are 20.6% (PPO) and 25.6% (CGFA-PPO) on Azorius Control
and 67.8% and 70.6% on Mono-Red Aggro, against a hand-coded heuristic that
reaches 78.3% on the same Mono-Red slice. The ablation shows the
scalar-only control at 69.4% and the no-calibration variant at 73.3%, so
the causal machinery is not what produces the win rate. Training cost is
about 150 GPU-hours on one RTX 3090.

Read plainly: **MageZero is the architectural reference and the paper is
not.** The paper's engine is weaker than ours, its action space is a flat
vector we could not express our decisions in, its agents lose to a script,
and it does not do the thing the question asks about. What it does supply,
and supply well, is an evaluation protocol and a way of thinking about a
factored value, both of which this program needs and neither of which
MageZero has.

## What Vizier already has that neither reference does

The gap between this repository and both references is not in the learning
machinery. It is that the hard part is already built.

- **The environment is the production rules engine.** A search position is
  a `MagicEngine` in `ExecutionMode::Search`
  (`crates/vizier-magic/src/game/analysis/hypothetical.rs`); a transition is
  the same reducer the live match runs, bounded by a work budget. MageZero
  had to fork XMage to get this and pays for it in heap pressure; the
  paper wrote a simplified simulator instead and inherited a 56-card pool.
- **Edges are complete decisions, not protocol steps.** An announcement
  with its modes, `X`, targets and a planned payment is one edge
  (`simulation_decisions.rs`), and cancelling is never an edge. That is
  the representation both references approximate and neither has.
- **The transposition key is a rules-state key.** Cursors, revisions and
  event chains are dropped, objects are labelled by two rounds of
  signature refinement over content and references, unordered regions are
  multisets, and two Sol Rings with one tapped key identically. A
  bisimulation test checks that positions sharing a key offer the same
  decisions to the same keys.
- **Permanents the rules cannot distinguish form classes** (`Context::classes`),
  so a twelve-attacker board offers forty-nine declarations rather than
  four thousand. This is exactly the symmetry a learned policy would
  otherwise have to discover from data.
- **A proof search exists.** AND/OR depth-first over decision edges under a
  turn objective, with proven and refuted keys retained across decisions,
  and a mana-loop witness that lets Basalt Monolith under Power Artifact
  prove in 360 nodes where 400,000 nodes of ordinary search found nothing.
  Neither reference has anything comparable, and a learned agent must not
  be allowed to replace it.
- **The evaluator is already observation-only.**
  `SearchEvaluator<O>::evaluate(&self, observation: &O, perspective: PlayerId)`
  cannot read the hidden completion of the world it is scoring. A value
  model trained against that signature learns E[win | observation], which
  is the right target under hidden information and is a property the
  architecture enforces rather than a discipline the trainer must keep.
- **Hidden information is explicit and its weakness is written down.**
  `sample_hypothesis` draws worlds without replacement from declared
  decklists; `belief_minimax` compares one root decision across up to 32
  of them. The [minimax record](bot-minimax.md) states that this is
  determinized minimax with strategy fusion and is not a solved
  imperfect-information policy. MageZero does not address this at all.

## What is actually missing

Three things, in the order they cost play strength.

1. **The evaluator's weights are chosen, not fitted.** The
   [search agent plan](bot-search-agent.md#6-evaluation) says so directly:
   "weights fitted from play rather than chosen" is the last item on its
   own list. A life point is 40, a creature is 60 + 45 power + 30
   toughness, an unblockable share adds 30 power, first strike 30 + 15
   power, indestructible 210. The record also shows how much these numbers
   matter: repricing life alone moved the browser duel result from 2 wins
   in 10 to 5 in 9.
2. **The evaluator cannot see abilities, cards in hand, or tempo.** The
   same section names the gap: activated and triggered abilities are
   invisible until they resolve inside the horizon, and there is no card
   quality, no regeneration, no protection as defensive value.
3. **Move ordering is a hand-written board reading.**
   `HypotheticalPosition::progress(actor)` orders edges by terminal first,
   then life, floating mana, untapped lands, hand, and creatures by power,
   and its doc comment is careful that it is "never a value". That is the
   slot a policy prior belongs in.

Note what is *not* on the list. The search is not obviously
evaluation-limited at the browser budget yet; it is limited by node cost
on wide boards and by a four-ply horizon. The green standoff recorded in
the search agent plan, twelve large creatures against eighteen small ones
with neither side attacking, is a horizon problem that a better leaf value
would help with but not a problem a policy network solves.

## What self-play generalizes, and what it does not

Self-play on a limited corpus does not produce an agent that plays well
against a deck a human builds. Both references say so, from opposite
directions. MageZero's author states it as the premise of the project:
it is "a framework for training and managing deck-specific RL agents",
each deck "a self-contained environment that can be mastered
independently", the problem reframed "from universal mastery to local
optimization". The paper tested the opposite claim and could not support
it: leave-one-out transfer across five archetypes inside a 56-card pool
gave PPO −4.7 points and CGFA-PPO −4.3 points, and the authors read the
negative gap as the held-out opponent mix being easier rather than as
transfer, warning that it "is a benchmark diagnostic, not evidence that
either agent solves transfer".

Three different failures hide under "an arbitrary deck". They have
different fixes and only one of them is a training problem.

1. **Unseen cards.** A model keyed on card identity has no embedding for a
   card outside its corpus. This is an encoder decision, not a data
   volume decision, and it is settled in step 3 below or not at all.
2. **Unseen strategic regimes.** A corpus of creature decks teaches that
   attacking is good. The evidence is already in this program: the green
   standoff and the chump-blocking regression in the
   [search agent plan](bot-search-agent.md#6-evaluation) are both artifacts
   of narrow decks, and a value fitted on that corpus would bake them in
   rather than expose them. This is the one failure more and more varied
   self-play actually fixes.
3. **No prior over the opponent's deck.** `sample_hypothesis` draws worlds
   without replacement from **declared** decklists. Against a deck the bot
   was not told about there is nothing to sample, and the search agent
   plan already lists "decklist priors for unknown opponents" as open.
   Self-play cannot fix this at any corpus size; it is an architectural
   gap.

### Why a closed roster changes the answer

The question is much better posed against a fixed opponent roster than
against the deckbuilder. Adventure is a Shandalar-style campaign, and the
natural training environment is that game's monster roster, on the order
of forty authored decks rather than the eight Revised recipes the current
audit covers. On a closed roster:

- Failure 3 disappears on the bot's side. A monster deck is authored, so
  its own decklist is exact, and the player's side is drawn from a
  campaign collection the host knows, so a prior over it is constructible
  rather than absent.
- Failure 2 becomes a sampling problem with a known support. Forty decks
  crossed with the player's starters is a few hundred matchups, and the
  throughput measured below plays all of them thousands of times.
- Failure 1 shrinks to the campaign's card pool, which is pinned and
  hashed and already a release identity.

This is exactly MageZero's per-deck thesis, and it is the setting where
its numbers are the relevant evidence: 16% for the minimax bot it
bootstrapped from against 66% for the learned agent on the same deck.
Train per monster, ship a small weight set beside the policy hash, and
the rollout machinery already exists.

The deckbuilder is the other case and it does not get the same answer.
`web/deck/catalog.json` carries 38,626 authorable cards against a few
hundred the engine plays today, and `claim_seat_with_custom_deck` is a
shipped path. Against a custom deck the honest expectation from any of
this work is "no worse than today", not "good".

### What transfers even so

The terms the current evaluator prices are mostly deck-independent:
a life point's value and the convexity of the last ten, card count,
lands to six, a creature's power and toughness, its unblockable share
against *this* board, first strike, trample, tapped. Fitting those from
self-play on a narrow corpus yields numbers that are roughly right
anywhere, which is why step 1 is both the cheapest step and the one whose
result survives a deck change. Learning that a named card is worth 340
does not survive anything.

Vizier's card pool helps here in a way neither reference's does.
Unlimited and Revised are largely vanilla creatures, simple damage, and
small auras, so a characteristic-first encoding covers most of what
matters. MageZero encodes Standard 2025, where card identity carries far
more of the meaning. The exceptions in this pool are real but narrow, and
they are the cards the puzzle suite is built from: Icy Manipulator, Lure,
Basalt Monolith under Power Artifact, Old Man of the Sea. No amount of
self-play on creature decks finds the Monolith loop. **The proof search
finds it, in 360 nodes, by search.** That is the argument for keeping the
learned part subordinate: the component that already handles an unseen
card correctly is the exact rules engine, not the model.

### What this requires of the plan

- **Randomize decks in self-play** rather than replaying fixed pairs.
  Sample from the supported pool and from the roster, seat-swapped. This
  is the single highest-leverage change for generalization and the
  measured throughput makes it nearly free.
- **Make held-out decks the headline metric.** Report the in-distribution
  and held-out rates and the gap between them, following the paper's
  protocol over decks rather than archetypes. An in-distribution win rate
  alone will look good and mean little.
- **Keep a graceful floor.** The fitted linear evaluator of step 1 is
  always computable. When the encoder's overflow bucket takes an unusual
  share of a position's tokens, fall back to it.
- **Never let a learned component gate legality, terminal detection or
  the proof search.** Degradation on an unseen deck must cost strength,
  not correctness.

Card coverage binds before any of this. The
[checkpoint's coverage gap](bot-checkpoint.md#exact-adventure-coverage-gap)
records that zero of eight complete monster recipes were admitted under
V8, blocked on regeneration, auras, continuous effects, variable damage
and zone changes; the recipient engine now owns that path and full-deck
duels remain open. A forty-deck self-play corpus is the right target and
it is downstream of running eight decks end to end.

## Measured throughput, 18 September 2026

`target/release/examples/bot_match_native`, this machine, 48 cores, one
game a thread, the 20-card red-green and white-green fixture decks:

| Worlds | Depth | Nodes | Mean search | Games | Wall |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 4 | 4,000 | 16.7 ms | 4 | 19.4 s |
| 1 | 6 | 20,000 | 57.1 ms | 2 | 32.1 s |
| 4 | 4 | 4,000 | 71.0 ms | 2 | 39.8 s |

Read these as decision costs, not as play. The fixture decks are twenty
cards, every game ends by decking at 277 decisions, and player two wins
all four, so the harness measures the engine and not the bot. Worlds are
linear in cost, as expected. The first row is the browser policy's budget
(`RECIPIENT_WORLDS = 1`, depth 4, 4,000 nodes, 3 s deadline).

### Where a node's time goes, 21 September 2026

Stage C asked for this profile and deferred it: report where the time
goes, and land an optimization only if the profile names a clear one. It
does. `search_node_bench` with `runtime-profiling`, on the `wide` board,
which is the combat position an arena game actually spends its time in:

| | µs | share of a node |
| --- | ---: | ---: |
| whole node | 343 | |
| `transposition_key` | 75.5 | 22% |
| — canonical labelling | 50.2 | 15% |
| — the hash walk itself | 23.1 | 7% |
| `evaluation` | 19.7 | 6% |

The single largest named component is the transposition key, and two
thirds of it is not hashing. It is `Labels::build`, which canonicalizes
object identity so two states the rules cannot tell apart hash equal:
collect 11.3, ranks 8.9, sign 20.7, order 8.6. Signing runs two
refinement rounds over every entity — 42 components and 42 objects on
this board, so 168 hasher constructions a node — and the collect pass is
a second full walk of the state, because the ranks it gathers are inputs
to the walk that produces the key.

The evaluator is 6% of a node. That is worth stating plainly next to
every result above: the leaf value this document spends its length on
costs a fifteenth of what a node costs, and the search budget is bounded
by the engine rather than by the model.

Equally useful is what the profile rules out. The characteristic memo is
healthy — one enumeration reports 42 lookups and **zero** derivations, so
characteristics are computed once per object per state and read from the
memo after that. The 514 lookups a node are hits. Nobody should spend
time there.

Making the key incremental was the optimization the profile named. It was
tried, and the answer is that it cannot be done and that the cost is not
where it looked.

**A truly incremental key is ruled out by what the key is for.** The
labelling exists so that two states the rules cannot tell apart hash
equal, and it assigns labels by sorting entities on a signature of their
content. One changed object can therefore permute every label in the
state, so there is no local update to apply — a Zobrist-style key would
have to give up canonical merging, which is the property the key exists
to provide.

**The cost is not allocation either.** A key makes 166 allocations and
59 KB on the wide board, 114 of them in `Labels::build`, which sounded
like the answer. Pooling the signature tables and the set-item buffers
removed eleven of them and byte-identical keys came out the other side —
and the search did not get faster: 322 µs a node against 319 µs
unpooled, three runs each. At roughly 50 ns for an allocation round
trip the whole 166 is about 8 µs of a 75 µs key. The work is hashing,
walking and sorting, not malloc, so that change was dropped rather than
kept for its own sake.

**The one real algorithmic lever was measured and rejected.** Signing
runs two refinement rounds, and the second is where a third of the key's
signing time goes. Dropping it is *sound* — labels only rename
identities, the walk hashes all content, and two states that collide
under coarser labels are isomorphic, which is what merging means — so it
looked like a free 13 µs, taking the key from 75.5 µs to 62.6 µs. Across
the six bench boards it is free on five. On t25 it is not: hits fall from
362 to 100 and the search reaches depth one where it used to reach depth
two. The second refinement earns its keep, and dropping it would have
been a silent regression in exactly the place a profile does not look.

What this leaves is a measurement and a gate rather than a speed-up. The
key is compute-bound on canonicalization that is load-bearing, and making
it cheaper is a redesign of the labelling scheme rather than an
optimization of this one. `the_bench_boards_keys_are_what_they_were`
writes down the key of every bench board so that any future attempt has
to show it computed the same thing: a wrong transposition key does not
crash, it silently answers one position with another's value.

One diagnostic was wrong and is fixed. The allocation report measured a
cold call, so it counted pooled buffers being filled rather than a node
paying for them, and it reported 732 allocations for a transition that
actually makes 35.

### Where a node's time actually goes, 22 September 2026

The profile above reads inclusive time, and spans nest, so it credits the
outermost span with everything beneath it. The profiler now records
**self** time as well — a span's inclusive time less its children's — and
sorted that way the answer changes shape. Per node on the wide board, of
343 µs:

| | self µs |
| --- | ---: |
| the key: walk 22.9, sign 20.7, collect 11.0, ranks 8.9, order 8.7 | **72.2** |
| `submit_once` | 33.9 |
| `preview_block_groups` | 16.7 |
| `project_battlefield` | 14.8 |
| `context_bindings` | 14.2 |
| `stage_inherit` | 12.2 |
| `mana_structural_uncached`, `sba_derive`, `mana_unit`, … | 5–11 each |

So the key is 21% and genuinely the largest single thing, and there is no
second hotspot: the rest is diffuse engine work in a long tail. Nothing
here can be fixed by finding the one slow function.

### Pruning has almost nothing left to take, 22 September 2026

If a node cannot get much cheaper, the other lever is to visit fewer of
them. The search is already iterative-deepening alpha-beta with a
transposition table, and it orders moves by the table's best move alone —
no killers, no history heuristic, no static ordering. That reads like an
obvious gap, so it was measured before it was filled. `SearchStats` now
counts cutoffs taken on the **first** action tried, which is what move
ordering is for:

| board | first-action cutoffs | actions tried a cutoff |
| --- | ---: | ---: |
| t23 | 209 of 209 (100%) | 1.00 |
| t25 | 1043 of 1047 (100%) | 1.00 |
| wide | 959 of 1003 (96%) | 1.04 |
| lord | 955 of 999 (96%) | 1.04 |
| t21 | 4 of 6 (67%) | 1.33 |

The ordering is already near optimal. The table move plus iterative
deepening finds the cutting move first almost every time, and killers and
history heuristics exist to raise exactly that number. There is nothing
for them to raise. What remains are techniques that skip work rather than
reorder it — late move reductions, futility pruning at the frontier — and
they are worth trying only after the node itself has been attacked.

### Alternative key shapes, 22 September 2026

The question the profile poses is whether canonical relabelling is worth
its 29 µs a node. It was tested by labelling entities in the order the
arenas hold them instead: a real labelling, cheap, and one that can only
under-merge.

The first attempt at that measurement was wrong in a way worth recording,
because it *looked* like a large win. Skipping the signature rounds left
every signature lookup returning nothing, `order` filtered every entity
out, and the key went out with no labels at all. The search then reached
depth 8 on t25 in half the nodes depth 2 had cost, which is not a
speed-up but a key that has forgotten which object is which: the root's
forty distinct children hashed to **five** keys. A transposition key that
over-merges makes a search look fast while it reads other positions'
values, and no test in the suite failed.

Measured properly:

| | canonical | allocation order |
| --- | ---: | ---: |
| distinct keys among t25's 40 children | **40** | 65 |
| t23 | depth 4, 965 hits | depth 3, 585 hits |
| t25 | depth 2, 362 hits | depth 1, 102 hits |
| wide | depth 8, 319 µs/node | depth 8, 307 µs/node |
| lord | depth 8, 413 µs/node | depth 8, 394 µs/node |

Canonicalization merges 65 positions into 40, and what it buys depends on
the board. On the spell puzzles it is worth a whole ply. On the creature
boards the arena actually plays it buys nothing measurable and costs 4–5%
— which is not enough to justify a key whose shape depends on the
position, and a key that changes shape is exactly the kind of thing that
fails silently.

That leaves two shapes untested, and they are the ones worth trying next
because neither gives up merging:

1. **Drop the collect walk.** `key_collect` and `key_ranks` are 19.9 µs,
   28% of the key, and they exist only to rank timestamps so that two
   states differing by a constant offset hash equal. A normalization that
   needs no global set — timestamps relative to a per-state reference —
   would under-merge at worst and remove a whole extra walk of the state.
2. **Carry signatures on entities.** `key_sign` is 20.7 µs to sign 84
   entities twice, and between a parent and its child almost none of them
   changed. A per-entity signature invalidated by the event journal would
   reduce the rounds to the entities that moved.

Neither is what it looked like, and the estimate above was wrong because
it read one span as one thing. Splitting `key_ranks` shows it is 8.8 µs
inclusive of which the **sorting is 1.2 µs**; the other 7.6 µs is
`reachable_snapshots`, which is reachability and not ranking. The honest
breakdown of the key:

| | self µs |
| --- | ---: |
| `key_walk`, the hash of the state | 22.7 |
| `key_sign`, two refinement rounds over 84 entities | 20.7 |
| `key_collect`, the gathering walk | 9.6 |
| `key_order`, five sorts and the label tables | 8.7 |
| `key_reachable` | 7.6 |
| the rank sorting | 1.2 |
| `key_referrers` | 0.7 |

**Dropping the collect walk is not available.** It gathers two different
things: the values the ranking sorts, which are worth 1.2 µs, and every
object and snapshot the state refers to, which is what decides
reachability. Reachability has to be known before signing, signing before
ordering, ordering before the key walk. The dependency is a chain and the
collect pass is its head.

What the collect pass did waste was hashing. Its sink is never finished —
the pass exists for what it gathers, and every mix it made was discarded
at the end of it — so it now writes to a sink that does nothing. That is
byte-identical by construction and worth 1.4 µs, taking `key_collect`
from 11.0 to 9.6.

**Carrying signatures on entities is blocked by the same coupling that
blocks everything else.** A round-one signature is a hash of an entity's
content *with its timestamps emitted as ranks*, and a rank is the value's
index among every timestamp in the state. One timestamp changing anywhere
can shift a rank, and a shifted rank changes the signature of every
entity that holds one. There is no per-entity invalidation to write,
because the dependency is not per entity.

That is the finding, and it is the same one the incremental attempt
reached from the other side. **The global rank normalization is what
makes the key non-incremental** — it is what lets two states differing
only in absolute timestamps share a key, and it is what couples every
entity's signature to the whole state. Every route to a cheaper key runs
through replacing it with something local, and that is a change to what
the key merges, not an optimization of how it is computed. It wants its
own design, measured against the merge-quality numbers above and gated by
`the_bench_boards_keys_are_what_they_were`.

One caution for whoever does it. Self time is kept on a stack, so a span
that outlives one opened after it credits the wrong parent: the first
reading of `key_ranks` split this way reported 8.9 µs of self time beside
a 7.6 µs child, which is arithmetically impossible and looked ordinary.

The number that matters for a self-play program is the one those rows
imply. A real vanilla-deck game is about 215 decisions
([search agent plan](bot-search-agent.md#6-evaluation), 8,593 decisions
over 40 games), so at the browser budget a game is a few seconds of single-thread
work, and this machine plays thousands of games an hour. **MageZero
reports 250 games an hour on 13 threads.** Self-play data volume is not
this project's constraint; it is roughly an order of magnitude better off
than the reference implementation, because the environment is a forkable
Rust engine rather than a JVM one.

The constraint is the other direction: a node on the wide board costs
about 506 microseconds and on these small boards tens of microseconds, so
**a network evaluation that costs more than about 50 microseconds changes
the search's shape rather than its quality.** That single number decides
the architecture below.

## Constraints a design has to respect

- **No tensor dependency is available.** `policy/dependencies.json` allows
  ten license identifiers and one registry;
  [dependency policy](dependency-policy.md) requires a design-level reason
  for any runtime dependency and refuses git and out-of-workspace path
  dependencies. There is no `tch`, `candle`, `burn`, `ort` or `ndarray` in
  `Cargo.lock`, and nothing ML-adjacent anywhere in the tree except one
  `numpy` import in an art script.
- **`unsafe_code = "deny"` workspace-wide**, so no SIMD intrinsics.
  Inference must rely on autovectorized `f32` loops, which is fine for a
  small dense net and rules out a hand-tuned quantized kernel.
- **The shipping target is a WASM worker**, `local/recipient-search.wasm`,
  under a 3 s deadline and an 8 s watchdog, loaded per encounter. Weights
  ride along in the artifact or beside it and count against download.
- **Two hard limits on Rust source** (800/1,500 lines a file, 80/200 a
  function, seven parameters) and a forbidden `too_many_lines`, so a
  network is several small modules, not one file.

Together these say: **inference in pure Rust, small; training outside the
shipped graph.** A dev-only Python trainer is permitted by the dependency
policy as a development tool, but a trainer written in plain Rust against
the same weight format keeps the whole loop reproducible under the
existing gates, which is how the rest of this repository works, and for a
model of this size costs little.

## Where features come from

Fitting the weights of the current evaluator is not learning. Its features
are as arbitrary as its constants, and a fitted weight cannot recover what
the feature map threw away.

Look at what `MaterialEvaluator` keeps. Per player: life through one convex
curve, a hand **count**, a land count saturating at six, floating mana, and
per permanent a size, an unblockable share, five keyword flags and a tapped
bit. Card identity survives only as a mana value on non-creature permanents.
So holding Lightning Bolt with two untapped Mountains and holding Wanderlust
with two untapped Mountains are the same position to this evaluator, and no
weight makes them different. That is a lossy projection to about a dozen
scalars a player, and everything downstream is bounded by what survived it.
The bound is informational, not architectural: an MLP over those same dozen
numbers is just as blind.

So the right distinction is not hand-designed features against learned
features. It is a hand-designed **theory** against a hand-designed
**schema**.

- A theory says "a creature is worth 60 + 45 power + 30 toughness". That is
  a specific strategic claim, and there are about a dozen of them in
  `evaluation.rs`.
- A schema says "every (zone, controller, card definition) gets a parameter,
  and every (zone, controller, characteristic bucket) gets a parameter, and
  every (step, characteristic bucket) cross gets a parameter". It makes no
  claim about value at all. Every number is learned.

Chess settled this. Stockfish's hand-tuned evaluation was the strongest in
the world and NNUE beat it decisively with a **linear-first model over a
dumb sparse basis**: HalfKP is nothing but (king square, piece, square)
triples, tens of millions of them, and nobody encoded passed pawns or
outposts. Those emerged. MageZero is the same move in a different costume,
hashing open-ended game tokens into two million slots rather than naming
strategic quantities.

**Self-play supplies labels, not features.** This is worth separating
carefully, because the two get conflated. AlphaZero discovered features
because a residual network sat over raw board planes; self-play gave it
unlimited labels on the distribution it actually played. The policy-improvement
ratchet, where search output is a better policy than the model and training
on it lifts the model, is real and it is the reason to self-play. But it
ratchets inside whatever the model can express. Run the ratchet over a
dozen scalars and it converges quickly to the best dozen-scalar evaluator,
which is not much better than the hand-tuned one.

Discovery therefore comes from the basis, and the basis has a cost curve:

| Basis | Discovers | Leaf cost | Byte-parity |
| --- | --- | --- | --- |
| Hand features, fitted | nothing | free | kept |
| Hand features, MLP | interactions among them | small | at risk |
| Sparse schema tokens, linear | which state facts and crosses matter | one dot product | kept if integer |
| Sparse schema tokens, MLP | interactions beyond the crosses | moderate | at risk |
| Attention over tokens | arbitrary token pairs | hundreds of microseconds | lost |

The third row is the one to aim at, and it satisfies every constraint this
repository imposes. A sparse linear model is incrementally updatable, since
the accumulator is a sum and the engine's journal already says which tokens
a transition changes. It is integer-exact, so native and WASM searches stay
byte-identical. It is one dot product at a leaf, inside the 50 microsecond
budget the measurements set. And it is **natively auditable**: sort the
weights and read what the model believes, which is worth more here than the
factored critic heads borrowed from the paper and makes them unnecessary.

A plausible schema for this pool, all mechanical, none of it a value claim:

- Per object, a token for (zone, controller relative to the perspective,
  definition id) and a second for (zone, controller, characteristic bucket),
  where the bucket is type, power and toughness bucketed, keyword set,
  tapped, damaged, summoning sick. The identity half is sharp in
  distribution; the characteristic half degrades gracefully on a card the
  corpus never contained, which is the answer to the generalization
  question above.
- Crosses anchored the way HalfKP anchors on the king: (step, active player,
  characteristic bucket), so the model can price a creature differently in
  an opponent's upkeep and in a declare-blockers step.
- For creatures, (power bucket, count of opposing creatures that may block
  it), which is the evasion term the current evaluator computes by hand and
  would then stop asserting.
- Life bucketed nonlinearly near zero, per player. Untapped mana by kind
  crossed with the castable mana values in hand, which is the tempo and
  card-quality signal the search agent plan lists as missing.

Note that the third and fourth bullets are places the hand-written theory
already guessed correctly. Keeping them as tokens rather than as formulas
lets the fit confirm or overturn them instead of assuming them.

**This does not reach zero prior.** Choosing which crosses exist is still
design, and a basis cannot express an interaction that is not present as a
cross. HalfKP was hand-designed too, and good chess feature sets took years.
The honest claim is that the prior moves from theory to schema, which
recovers most of the discovery, and that removing it entirely needs a deep
model over raw state, which costs the leaf budget and the byte-parity
guarantee. That trade should be made deliberately, not by drifting into it.

## Proposal

Five steps. Each is separately useful, each has a gate on the existing
harnesses, and the program can stop after any of them. Step 1 is a control
and a floor rather than the strength path; step 3 is where features stop
being asserted; step 4 is the one that should produce a real gain; step 5
is the only speculative one.

### 1. Make the current evaluator fittable

Refactor `MaterialEvaluator` so its constants become a named weight vector
and the observation becomes a feature vector `phi(observation, perspective)`
with the same terms it already prices: life and the squared last-ten-points
penalty, hand count, lands to six and beyond, floating mana, a creature's
power, toughness, unblockable share, first strike, trample, indestructible,
banding, defender, tapped, spells on the stack by kind, other permanents by
mana value. The current numbers become the initial weights and the current
behavior is byte-identical at those weights.

Then fit them. Emit `(phi, outcome)` from native self-play, fit by logistic
regression on the eventual winner, and map the fitted probability back to
`SearchScore`. This is exactly what the paper's SCM does for its
`WinProb` node, whose weights "are learned online from game outcomes by a
logistic-regression head", and it is what the search agent plan already
asks for.

Gate: the frozen puzzle sweep still solves 22 of 24; twenty games a seat
through `scripts/bot-remote-duels.sh` against the V2 policy do not lose
ground against the recorded 9 in 20 white and 14 in 20 green.

Cost: no new dependency, no artifact change, a few hundred lines.

**Be clear about what this step is for.** It is a calibration, a control
and a floor, not the path to strength. Its ceiling is the best evaluator
expressible in a dozen scalars, which is close to the hand-tuned one; the
plausible gain is the miscalibration the life repricing already showed,
not new knowledge. Its lasting jobs are that it is the fallback when the
learned model meets a position it cannot represent, and that it is the
baseline the rich model in step 4 has to beat before anyone believes the
rich model learned anything. Do it first because it is cheap and because
without it step 4 has no control, not because it is the payoff.

### 2. Report the evaluation protocol honestly

`scripts/bot-duels-summary.py` reports raw win counts. Twenty games a seat
gives a 95% interval roughly ±22 points, which is wider than every
difference the search agent plan has recorded, and the plan itself notes
that "five a seat here were noise".

Adopt the paper's protocol, which is the one genuinely reusable thing in
it: paired seeds so both agents see the same shuffles from both seats,
Wilson intervals on each rate, a paired bootstrap on the difference, and
Holm correction across a pre-registered family of comparisons. The paper
runs 7 paired seeds and 300 episodes for its full protocol and is explicit
that its own headline table, at 2 seats and 30 episodes, is "exploratory
diagnostics rather than confirmatory claims". A learning program without
this cannot tell a real gain from a shuffle.

Gate: the summary script reports an interval and a paired p-value, and a
rerun of a recorded batch reproduces its numbers from the retained logs.

Cost: a Python script. No Rust change. This should land before step 1's
result is believed.

### 3. A feature extractor and a self-play corpus

Define a sparse token encoding of a search observation, following
MageZero's shape but built from what Vizier already computes rather than
from hashed strings.

MageZero hashes arbitrary game-object tokens into a 2M-slot table because
XMage gave it no canonical vocabulary. Vizier has one: the rules key
already labels objects by signature refinement, already reads unordered
regions as multisets, and already groups indistinguishable permanents into
classes. Tokens drawn from those labels are **symmetry-invariant by
construction** — two Forests with one tapped produce one token set
whichever is tapped — where MageZero has to learn that invariance from
data. Keep the hierarchy idea, where a creature's green tag also feeds a
board-wide green count, and keep the discretization of numbers into
threshold tokens; drop the 2M-slot hashing in favor of a per-cardpack
vocabulary with an overflow hash bucket, since the Unlimited playtest pack
is small and pinned and its hash is already a release identity.

Then capture. Extend the native harnesses
(`examples/bot_match_native.rs`, `recipient_versus_v8.rs`, which already
have `VIZIER_RECIPIENT_CAPTURE_DIR`) to write, per decision: the token
set, the acting perspective, the enumerated decisions with their edge
features, the decision taken, the search's completed-depth values over the
root candidates, and the eventual game result. Games come from the
existing closed-loop matches at a search budget, seat-swapped and paired.

Gate: a corpus of 10,000 games writes and reloads deterministically; the
encoder is stable across a fork and a transition, checked the way the memo
verification checks characteristics; the corpus round-trips byte-identically.

Cost: a codec and a capture path. Still no dependency and no network.

### 4. A learned value over the schema, linear first

Replace `MaterialEvaluator` behind the same trait with a model over the
step-3 tokens, and **try the linear model before adding any nonlinearity**.
An accumulator is the sum of one weight vector per active token; the value
is a dot product on it. Train against the game result blended with the
search's own backed-up value in MuZero style, y_i = λy_{i+1} + (1−λ)h_i at
λ near 0.9, which is the one training detail from MageZero worth copying
verbatim.

Linear first is not timidity, it is the ordering the constraints dictate.
The first NNUE was tiny and already beat a hand-tuned evaluation that had
been the world's best; depth earned its place later. Here the linear model
is the only option that keeps integer exactness, keeps the leaf to a dot
product, keeps the accumulator trivially incremental, and stays readable.
Add a hidden layer only when the linear model's held-out value loss has
plateaued **and** the plateau is measurably above the loss a larger model
reaches offline. Otherwise the depth is buying nothing and costing three
guarantees.

Make the accumulator incremental. The engine already tracks what each
transition's events changed, which is how the characteristics memo
inherits across a transition, so the same journal tells the accumulator
which token deltas to apply rather than recomputing the sum. This is the
NNUE structure and it is what keeps the leaf under the 50 microsecond
budget the measurements above set.

**Not a transformer.** MageZero's attention layer exists to fix
co-occurrence blindness in a summed embedding, the author's "Skrelv
problem", and it costs him roughly 100 batched inferences a second. At
Vizier's node costs an attention pass over 200 tokens at every leaf would
be several hundred microseconds and would cut search depth by more than a
better value could return. Recover the co-occurrence signal in the schema
instead, through the crosses listed above, which is the hierarchy
MageZero's own feature design already uses.

Skip the paper's factored critic heads. The intent behind them, an
auditable value, is right, but a sparse linear model is already auditable
by sorting its weights, and the paper's own ablation shows the factored
critic does not improve win rate: scalar-only reaches 69.4% against full
CGFA-PPO at 70.6% on its Mono-Red slice.

**Show that discovery happened, do not assume it.** Three checks, all
cheap: held-out value loss against the step-1 fitted hand-feature model,
which is the control the whole step needs; an ablation per token family,
removing one and measuring the loss delta; and an inspection pass that
prints the largest weights and the largest crosses. The third is the one
that tells you whether the model found something the hand theory missed,
and it is readable prose in a way a hidden layer is not.

Gate: at the browser budget, leaf cost stays under 50 microseconds
measured on `search_node_bench`'s wide board (the first run found this
gate is not the binding one: a fresh sparse encode per leaf already costs
about what the hand-written evaluator costs, so incremental accumulation
is an optimization rather than a precondition); the puzzle sweep still
solves 22 of 24, since a puzzle is decided by the terminal test and a
value change must not break one; the paired protocol from step 2 shows a
gain against the step-1 fitted hand-feature evaluator; the WASM replay of
captured searches stays byte-identical to native.

That last clause is why the arithmetic is integer. The program's existing
guarantee is that native and WASM searches produce identical bytes, and
floating-point evaluation across two targets will not. Quantized integer
weights with an integer accumulator keep the guarantee by construction, as
NNUE's do. This is a constraint the linear model satisfies for free and
the first thing a hidden layer puts at risk, which is a further reason to
earn the hidden layer rather than assume it. If it is ever given up, it is
given up deliberately, with the reason recorded and the frozen fixtures
rebaselined.

### 5. Policy priors, then search, then self-play

Only if step 4 shows the search is evaluation-limited rather than
depth-limited.

**Score enumerated decisions, do not index an action vocabulary.** This is
where both references are wrong for Vizier. The paper's 478 flat slots
cannot express a block assignment or a payment plan; MageZero's four heads
are a partial fix with 20 usable logits on the priority head. Vizier
enumerates complete decisions already, so the policy is a function of
(position tokens, edge features) scored per candidate and softmaxed over
the enumerated set. Edge features come from the decision itself: its kind,
the definition announced, its mana value, its targets' classes, the counts
in a declaration pattern. This has no fixed vocabulary, handles a board
that offers forty-nine declarations, and degrades gracefully on a card the
model never saw.

Use it first as **move ordering only**, replacing `progress(actor)`'s
ordering while leaving it as the tiebreak. Move ordering cannot change an
alpha-beta value, so this is a strength gain with no correctness surface
at all, and it is measurable immediately as nodes to the same completed
depth. The proof search benefits most: its edge order is currently the
board reading, and a puzzle that proves in 360 nodes with good ordering
proves in none with bad.

Only after that consider PUCT. The `SearchPosition` trait was written for
it — `information_key(viewer)` exists precisely to group indistinguishable
actor histories, and the minimax record says an MCTS consumer can reuse
`legal_actions`, `fork_after`, terminal values and observations unchanged.
Two cautions. First, an MCTS replacing alpha-beta gives up the proof
search's exactness, so it must sit beside it and not above it: prove
first, search second, as `proven_decision` already does. Second,
MageZero's choice to drop Dirichlet noise and temperature sampling because
"MTG already has a lot of inherent randomness" conflates environment
stochasticity with policy exploration; a self-play loop that never
explores off-policy will converge on whatever the bootstrap heuristic
liked. Keep root noise.

And keep the determinization honest. Learning a value over observations
does not remove strategy fusion from `belief_minimax`; it only stops the
leaf from cheating. The minimax record's statement that this is not a
solved imperfect-information policy stays true after every step here, and
a learned agent must not be described as having fixed it.

## What the first run measured, 19 September 2026

The pipeline ran end to end on the eight Revised monster recipes: a
self-play capture with the material evaluator on both seats, a fit, and a
paired arena of the fit against the material evaluator. Both seats ran
one search, one action set and one node budget, and every matchup was
played twice on one shuffle with the seats exchanged.

**The learned evaluator lost.**

| | |
| --- | ---: |
| Material wins | 60 |
| Learned wins | 2 |
| Paired score | 0.022 |
| 95% bootstrap interval | [0.000, 0.054] |

The corpus behind it: 560 games, 194 decided, 85,918 rows over 26
matchups, captured in 3,003 seconds on 48 cores at 4,000 nodes a search.
The fit reached a held-out-matchup log loss of 0.6455 against a constant
predictor's 0.6933, so it learned something, and very little.

**It lost for a reason its own weights state.** Sorted by weight, the
model's largest terms are card identities: `graveyard theirs Lord of
Atlantis` at +5.6 against `graveyard mine Lord of Atlantis` at −6.2. The
model recognizes which deck it is. As a leaf value inside a search that
is worse than useless, because it barely varies across the decisions the
search is choosing between, which is the only thing a leaf value is for.

The corpus is the cause, and the defect is structural rather than a
matter of size. Every position in a game carries that game's single
label, so nothing in the data distinguishes a good position from a bad
one *within* a game. Across games the one signal that separates labels is
which decks were playing. The fit found it, as it should have.

Two smaller findings correct this plan where it guessed.

- **Leaf cost is not the binding constraint.** The plan set a 50
  microsecond leaf budget and made incremental accumulation a
  prerequisite. Over the same arena the learned evaluator spent 18,830
  seconds of search against the material evaluator's 20,670, on 3.16
  million leaves against 3.72 million. A fresh sparse encode per leaf
  already costs about what the hand-written evaluator costs. Incremental
  accumulation is an optimization to take when the model grows, not a
  precondition.
- **Splitting a corpus by game is not enough.** A matchup played a
  handful of times nearly determines its own winner, so a held-out game
  of a trained matchup can be answered by recognizing the decks. The
  first corpus scored 0.99 accuracy that way. The split holds whole
  matchups out, and a second figure reports an unseen shuffle of a
  trained matchup so the gap between them stays visible.

**Three engine faults surfaced, because a search explores lines a
heuristic never reaches.** Each was isolated to a card and a line with a
decodable state record, through a fault recorder added for the purpose;
`SimulationError::Rules` had discarded everything that identifies a bug.
An Aura ability whose attached creature had left faulted rather than
resolving for nothing, stopping 24 of 56 matchups. An unaffordable
optional payment deadlocked the search, because declining is a cancel and
the enumeration drops every cancel, stopping 10 more. Both are fixed,
each with a test. `EventApply` after Uthden Troll regenerates, "stage
refused: Precondition" in the combat damage step, reached about 2% of
games; it was two regenerations in one batch each replacing a combat
record the other had already changed, and it is fixed. Across 45
matchups the roster went from 6 decided and 21 failed to 21 decided and
2 failed.

## What the second run measured, 19 September 2026

Stages A, B and C are built, and step 1 and step 2's script with them:
the hand-written evaluator's constants are a named weight vector over a
feature map, the duel summary reports Wilson intervals and a Holm
corrected paired bootstrap, a captured position carries the value the
search backed up at it, identity is penalized per family and controlled
against, and a game that reaches the turn cap is scored rather than
discarded. The corpus is 224 games at 4,000 nodes on 48 cores, 5,597
seconds, 28,798 rows over 28 matchups.

**The learned evaluator still loses, by far less.**

| | first run | second run |
| --- | ---: | ---: |
| Paired score | 0.022 | 0.303, and 0.383 on a decisive arena |
| 95% bootstrap interval | [0.000, 0.054] | [0.224, 0.388], then [0.327, 0.444] |
| Arena games decided | 37% | 56%, then 83% |
| Held-out matchup log loss | 0.6455 | 0.5320 |
| Largest weights | card identities | life and the life difference |

**Stage A's gate is met.** The largest terms are now `life-diff bucket 1
my-turn` at −0.94 and `life theirs bucket 2` at +0.88, where the first
run's were `graveyard theirs Lord of Atlantis` and its mirror; ten of the
forty largest price a named card, against thirty-one on a corpus labelled
the old way. Held-out matchup loss is 0.5320 against the gate's 0.60 and
the constant predictor's 0.6931. The fitted link reaches 0.4634 against a
base rate's 0.6927, so the search's own value does predict the winner,
and the blend spreads targets at 0.329 where a game result alone spreads
0.483: every position now carries a number that differs from its
neighbours, which is what the first run's corpus could not supply.

One capture change did most of the work of making that possible. A
position is recorded where a search runs and not before: most decisions
are a forced pass taken without searching, and capturing those filled
four rows in five with a position that had no value of its own. The share
of rows carrying a completed search value went from 19% to 89%.

**Stage B says identity stays, and says less than the loss suggests.**
The characteristics-only control reaches 0.6205 against the full model's
0.5320, so dropping the four identity families costs held-out loss rather
than saving it, and the decision the gate drives is to keep identity.
Played against the full model in the same paired arena, though, the
control scores 0.527 with an interval of [0.426, 0.628]: no separation at
all. Identity buys a tenth of a nat of held-out loss and no measurable
play, which is the more useful reading of what it is worth, and it is a
reminder that a loss and a win rate are not the same measurement. The
arena behind that is 48% decided, so it cannot rule out a small
difference either. The ablation ranks the families that matter: life +0.0430, evasion
+0.0335, hand-card +0.0249, creature-count +0.0246, graveyard +0.0186.
Five families have a *negative* delta, meaning the fit is better without
them, `permanent-size` worst at −0.0491. Those are schema the corpus
cannot yet support.

**The fitted hand theory is the control it was meant to be.** Step 1's
weight vector, fitted on the same corpus, reaches 0.5786 held out, so the
sparse model beats it by 0.047 and the comparison is finally between two
fitted things. Some of its numbers move a long way from the asserted
ones — `defender-power` from −27 to +184, `banding` from +30 to −78 —
which are terms the corpus barely exercises rather than discoveries.

**Stage C's gate was not met at first and is met now.** At 4,000 nodes
and a 1,800-second clock 63 of 112 arena games reached a result, 56%
against the gate's 80%. Re-measuring the budget rather than guessing at
it found 2,000 nodes, a 3,600-second clock and a forty-turn cap, where
the arena decides 93 of 112 games, 83%, and keeps the same share of
games with a winner as the widest budget. On that arena the paired score
is **0.383 with an interval of [0.327, 0.444]**, against 0.303
[0.224, 0.388] on the arena that discarded half its games. The material
evaluator is still ahead; the difference is that the number can now be
quoted.

Step 1's gate is met directly: the frozen sweep solves 22 of 24 with T17
and T22 failing in graph export before any search, which is where it
stood. Running it needed a fix of its own. The sweep took a compiled
manifest of dense definition indexes pinned to the hash of the pack they
index, so the copy that was being carried between hosts had gone stale
and every puzzle failed to create rather than to solve. The authored
puzzles name Oracle identities and the repository owns them, so the
sweep now resolves them against this tree's pack when no manifest is
named.

The wide-board profile says where the rest of the time goes, measured on
`search_node_bench`'s `wide` board under the profiling build: `expand`
206 µs a node inclusive over 492 lookups, `legal_actions` 122, the
`advance_forced` continuation 115, `context` 108 and `project_with` 88.
`transposition_key` is 73 µs a node with no lookups at all, 27% of the
node spent hashing and refining signatures. No leaf evaluation appears in
the top twenty-five, which confirms the first run's finding that leaf
cost is not the binding constraint. These are
[the representation work](bot-state-representation.md)'s numbers, not
this plan's.

**A fourth engine fault surfaced, and it was a livelock rather than a
stop.** A blocker whose only attacker leaves combat leaves the record
with it, but the damage step went on listing it among the creatures that
still owe regular damage; a combat record naming a permanent it no longer
holds fails the state's own validation, and staging refused the
transaction as a bare `EventApply`. A refused command changes nothing, so
the same priority was offered again: one game passed priority 2,800 times
in a single combat damage step before its decision budget ran out, and
was counted as an unfinished game. Two paths reach it, a first striker
that dies to the blocker it failed to kill and a regenerating attacker,
and both are fixed with a compliance case that faults without the change.
The harness hid it: its dispatch checked only for a rejection and let a
fault and a work yield through silently. Across 45 matchups the roster
now plays 23 decided and 22 unfinished with **zero failures**, where the
first run recorded 21 decided and 2 failed.

### What the Shandalar roster found, 22 September 2026

The September card work made the original Shandalar opponents playable:
all fifty-five decks the Adventure repository authors on
`codex/original-shandalar-monsters` resolve against the pinned supported
playtest pack, checked against the pack and not against the card list.
They are a different kind of deck from the eight Revised recipes — five
colours, artifacts, power cards, and decks built around a theme rather
than a curve — which is the variety a leaf value has to price if it is to
generalize past the roster it was fitted on.

Two consequences, one planned and one not.

The planned one is that matchups grow as the square of the roster. Eight
decks are 28 pairs and fifty-five are 1,485, so a batch samples them now:
a deterministic shuffle rather than the first N pairs, which would take
every pairing of the first few decks and none of the rest, with each
matchup keeping its own index so a corpus still holds out whole pairings.
The default roster and its 28 pairs sit under the cap, so every result
recorded above stays comparable.

The unplanned one is that **about 12% of their matchups fail the search
outright**, where the Revised eight never did. Sixty matchups produced
seven failures, and instrumenting every construction site of
`SimulationError::UnsupportedProfile` named them rather than leaving them
as a category:

| | share of failures | site |
| --- | ---: | --- |
| a special action is offered | 3 of 7 | `simulation_actions.rs:472` |
| a combat profile | 1 of 7 | `simulation_combat_actions.rs:70` |
| `InvalidAction`, not located | 3 of 7 | — |

The first is the largest and the most understandable.
`VisibleActionKind::TakeSpecialAction` is how the projection offers an
effect's payment and how life is paid for mana, and the simulation's
action enumeration has no case for it, so a board where one is offered
refuses to project at all and the search returns nothing for the whole
position. Supporting it is a new action kind carried through enumeration,
dispatch and transition rather than a small fix.

A fourth gap is latent rather than reached, found while diagnosing the
others. `projection_simulation_ability.rs` matched an activated ability
on the stack with `let [ability] = abilities.as_slice()`, so a card whose
activated ability is on the stack had to have exactly one ability or the
position would not project. That is true of most of the Revised recipes
and false of twenty-five cards in the Unlimited fixture alone.

#### What the fixes were, 22 September 2026

Three of the four were a refusal where support already existed, and one
is missing support. Sixty matchups now produce **one** failure rather
than seven.

**A required attacker is not an unsupported profile.** The declaration
enumeration refused any offer where a creature had to attack, so a board
holding Juggernaut — or anything under Siren's Call, which grants the
requirement to a whole side — produced no legal actions at all. Required
attackers are now held out of the subset enumeration and added back to
each, so every declaration offered contains them and none is the empty
one production would refuse. The rules half was already covered by
`attacks-each-combat-rejects-omission`; what was missing was the search
offering a declaration for the rules to accept, and
`attacks-each-combat-allows-a-partial-attack` is the positive case
beside it.

**A special action is one missing option, not an unreadable position.**
`VisibleActionKind::TakeSpecialAction` — an effect offering a payment, or
life paid for mana — has no simulation action to carry it, and refusing
the whole position cost far more than the option does. It is now left out
and the enumeration's completeness flag says so, which the search already
reads, so a horizon reached without it is reported as truncated rather
than as exact.

**An enumeration proposes and production decides.** An X spell can offer
a value of X whose targeting then has nothing legal to choose, which only
the announcement discovers; the engine rejected the command and the
search turned that into an error that aborted from the root. There is now
a `SearchTransition::Illegal`, and a refused edge is dropped with the
action set marked incomplete. The distinction matters at exactly one
boundary: an answer from a *caller* is not this engine's own proposal, so
`fork_after_answer` still reports a forged answer as an error, which two
existing tests insist on.

**A token is a public typed fact.** The last failure was a token on the
battlefield: handles are bound by sorting the visible permanents on their
typed facts, and the search path refused to sort a token at all, so the
board offered no actions. The semantic path had accepted a token's
definition since it was added; the search path kept the original refusal.
Both paths accept it now, and only a face-down permanent stays refused,
where the identity genuinely is not visible.

The restriction looked load-bearing and was worth checking rather than
lifting. An existing test asserted the refusal, and the binding module
warns that the semantic allowance "does not authorize an executable
root": handles number from the frozen root bindings upward, so two sides
disagreeing about whether a token is in the ordering would name different
objects by the same handle. It holds up. The enumeration and the
root-action validation both read this one function, and the recipient
search WASM is this crate compiled rather than a second implementation,
so there is nothing for the numbering to drift from; the parity check
passes.

With that, **sixty matchups of the Shandalar roster fail none**, where
they failed seven before.

The combat analysis read a token the same wrong way and no longer does.
`position.rs` collapsed every permanent to a `CardDefId` before asking
anything of it, so a token was `IncompletePublicFacts` and took the whole
observation with it. It asks a permanent exactly two things — is it a
creature, does it have this keyword — and a token answers both from its
own definition, so the identity is carried through instead of being
collapsed.

That path is **not reachable today**, and the change is recorded as
preparation rather than as a fix for an observed failure. A combat
analysis admits a pinned list of core ruleset hashes, and a pack whose
capabilities include making a token is not on it: the shipped pack and
the bench pack are both refused before any permanent is looked at, and
adding a token-making card to the admitted fixture takes that fixture off
the list too. So the token branch could not have fired, and no test can
be written that fails without the change. What is tested is the part that
is real — the pack answering a token the two questions — so the reading
is already right when the profile admits one.

The same discipline settled the multi-ability fix, which first shipped
with a fallback to the card's single ability when the announced identity
did not match. That was a hedge, and the wrong one: an ordinal addresses
an ability within its owner, so an ability the source does not own has an
ordinal that would name something else to whoever read it. The fallback
was instrumented across 1,282 tests and thirty matchups, fired **zero**
times, and is gone; matching by identity is the exact test for whether
the ordinal means anything, and a granted ability is honestly reported as
an unsupported profile.

### What scale this program has actually been running at, 22 September 2026

Every result above should be read against a number none of them states.

| | games |
| --- | ---: |
| AlphaGo Zero | ~4,900,000 |
| AlphaZero, chess | ~44,000,000 |
| **the largest corpus here** | **560** |
| the corpus every recent fit used | 73 |

That is four orders of magnitude, and it is not a detail. Self-play value
learning is a method with an operating scale, and this program has been
testing it roughly 9,000 times below that scale and reading the answers
as verdicts on the method. "A fitted leaf value loses to the
hand-written theory" is true, and what it measures is a fit on 73 games.

The schema makes the mismatch concrete. It has **1,048,576 slots**. At
389 rows a game, a corpus that supports a basis that wide -- say twenty
rows a slot -- is about 100,000 games. The measured capture rate is 560
games in 3,003 seconds on 48 cores, so:

| games | days of this machine | rows |
| ---: | ---: | ---: |
| 10,000 | 0.6 | 2.5M |
| 100,000 | 6.2 | 25M |
| 1,000,000 | 62 | 250M |

100,000 games is **six days**, not a research programme. The basis was
sized for roughly that and has been fed 73.

#### The curve says we cannot yet see the curve

Whether more data would help is answerable directly, by fitting the same
corpus at several training sizes against a fixed held-out set. Holding
the split fixed matters: subsampling both moves the yardstick with the
measurement, and the first attempt at this produced a "curve" that ran
0.09, 0.20, 0.64, 0.49, 0.61 purely because the held-out matchups
changed underneath it.

Done properly, with the base's own loss stable from about thirty games:

| training games | held out | the base alone | gain | occupied slots |
| ---: | ---: | ---: | ---: | ---: |
| 8 | 0.7966 | 0.8868 | 0.090 | 1,079 |
| 16 | 0.7479 | 0.7548 | 0.007 | 1,325 |
| 30 | 0.6213 | 0.6489 | 0.028 | 2,053 |
| 45 | 0.5800 | 0.6531 | 0.073 | 2,395 |
| 60 | 0.6066 | 0.6513 | 0.045 | 2,647 |

The gain over the base goes 0.028, 0.073, 0.045 across the comparable
rows. It is **not monotone**, and the swing between adjacent sizes is
larger than the gain itself. At this scale the learning curve cannot be
read at all: we are not only below the scale where the method works, we
are below the scale where its progress is measurable.

The occupied-slot column says the same thing from the other side. The
model is still finding new features to occupy with every batch of games
and shows no sign of saturating. A fit whose capacity is still expanding
linearly in its data is nowhere near the data it wants.

#### What this changes

It does not rehabilitate the fitted models; 0.362 is still what they
played. It changes what those numbers are evidence *about*. They are
evidence about 73 games, and the stages above should be re-read with
that attached — in particular the stage D gate, "each generation beats
the one before it", which asked a 112-game corpus to ratchet and was
never a fair question.

Two things follow, in order of cost.

**Extract more from the games already played.** The capture records the
backed-up value of *every* root candidate, and the fit uses two of them:
the chosen one and one other, as a ranking pair. A decision offers on
the order of a hundred candidates. Treating the root's values as a
distribution to match, rather than a pair to order, is something like a
fifty-fold increase in supervision per game at no additional game cost,
and it is the nearest thing this program has to AlphaZero's policy
target — which is most of where that method's sample efficiency comes
from, rather than the game count alone.

**Then buy the games.** 100,000 is six days. The question that decides
whether to spend them is whether the learning curve has a slope once it
can be seen at all, and that is answerable at 10,000 games in under a
day.

A third thing follows for the residual specifically. Learning a
correction to a strong prior needs less data than learning a value from
nothing, because there is less to learn, and the residual is already the
best-playing fit at 0.403. If the data story is right, the residual
should be the first thing to improve with scale and the natural subject
of the 10,000-game test.

### The review before the corpus, 22 September 2026

Before spending days of machine time on ten thousand games, the pipeline
was reviewed end to end -- by reading the code and, where the code's intent
and its output could differ, by reading the bytes of the corpus it wrote.
Several defects would each have made the large corpus worthless, and some
of them had been quietly shaping every result recorded above.

#### What was wrong, and is fixed

| defect | how it was found | effect |
| --- | --- | --- |
| **the harness's search played the first-listed move when no ply finished** | 41% of the Shandalar corpus's rows (31% of the Revised one's) carry no root value, which means no ply completed | enumeration lists the empty attack and the empty block first, so those moves **never attacked or blocked** -- on exactly the wide boards where the budget runs out. Every capture and every arena ran this way; production's `belief_minimax` did not |
| composition trained on buckets play never visits | the capture told every seat the opponent's list; nothing that plays told anyone | the composition families were fitted on `Disclosed` tokens and silent on the `Pool`/`Few`/`Many` ones play produces |
| ranking pairs compared bound against bound | the search's own documentation: only the chosen candidate's value is exact | most of the "fifteen constraints a decision" were noise |
| settings chosen on the split they were reported on | reading the sweep | the committed claim that the default rate was "fifty times too large" was noise on eight matchups, and chosen on validation the opposite rate wins |
| the stride sampled one seat | every captured decision had an even global index | per game the majority seat took a median of 66% of captures, up to 98% |
| regularisation did not scale with the rate | reading the fit loop | rate and regularisation were one confounded knob |
| lambda per captured row | reading the targets | a target's horizon depended on the stride and the forced-move ratio |
| no uncertainty on any loss | -- | differences of a hundredth were read as findings; on eighty games the intervals are several hundredths wide |
| candidates on rows that never read them | corpus bytes | 28% of the file |
| a private copy of the split constant | reading `learn_material.rs` | would have measured the material fit on different matchups from the trainer's |

The fallback is the one to dwell on, because it changes how to read the
whole programme. Every arena compared two evaluators whose searches both
gave up on a third or more of their decisions and then played passively,
so every paired score above measures evaluators through a heavy layer of
identical noise, and the standoffs that fill 46% of the new corpus's rows
are most plausibly this rather than the decks. None of those numbers is
retracted, since both seats suffered alike, but none should be read as a
clean measurement of an evaluator either.

#### What a capture looks like after the fixes

Eight games on the Shandalar roster, capped at four minutes each -- a check
that the fixes behave as the analysis predicts, not a result:

| | before | after |
| --- | ---: | ---: |
| standoffs among decided games | 13 of 66 | 0 of 8 |
| searched decisions with no completed ply | 41% | 9.4% |
| of which no candidate was reached at all | -- | 5.0% |
| milliseconds a searched decision | 3,765 | 788 |
| corpus bytes nothing reads | 28% | 0% |

The fall in *failed* plies is worth noticing because the fix does not touch
whether a ply completes, only what is played when one does not. The likely
reading is a feedback loop: a passive fallback lets boards clog, a clogged
board makes the search fail more often, and a failed search plays passively
again. For the 5% where the first ply reached nothing, the harness now
chooses by one static evaluation of each candidate rather than taking the
first one listed.

The per-game seat share of captures is still uneven, a median of 67%, but
it now follows each seat's share of *searched* decisions -- the more active
player has more real choices -- rather than which seat happened to act on
even decision indices.

#### What is still open

- **The budget is not what the regimen assumed.** Ten thousand games was
  costed from the Revised capture rate as under a day. The Shandalar
  capture ran eighty games in 4,056 seconds -- 3.8 seconds a searched
  decision -- which puts ten thousand at nearly six days. The fallback fix
  may shorten games that used to stall; the throughput of a capture after
  it is the number to plan from, and the regimen's size should follow it.
- **Engine faults in about 4% of games.** `InvalidInFlightChoices` at the
  end step on large boards and `NoLegalActions`. They drop games
  non-uniformly -- whichever cards trigger them are under-represented --
  and a faulting capture now leaves a state snapshot to fix them from.
- **Memory.** A corpus is read whole, at about four times its size on disk:
  roughly nine gigabytes at ten thousand games, and a hundred thousand will
  not load. Streaming or a compact row is needed before that step, not
  before this one.
- **The residual's scale is typed by hand.** `material+OUT@2342` carries the
  link's scale, which moved from 636 to 2342 between two corpora. It should
  travel inside the weight file.
- **Lambda is a judgement.** At 0.95 a decision a target looks about a turn
  ahead, so an early position's target is almost entirely the search's own
  value and hardly the result. That distils the search, which is the
  bootstrap self-play relies on, but it caps a fit near what a depth-four
  search already knows. It cannot be chosen on validation -- the validation
  loss is against the result, which would drive lambda to one -- so it
  needs a decision rather than a sweep.
- **`score` ignores the base**, so it misreports a residual model.

### The regimen for a corpus worth the name, 22 September 2026

Two changes landed before any of this is captured, because a corpus
records what the schema and the format hold when it is written and a
capture that predates either has to be done again.

**Composition is in the schema.** Three crossed families carry a
ten-bucket summary of the opponent's deck — nine shapes and one for a
deck nobody disclosed. The
[strategy](bot-composition-embeddings.md) explains why it is only ever a
cross.

**A decision keeps six candidates, not two.** Measured on the same three
games, 356 ranking pairs against about a hundred, for a corpus 1.63 times
the size.

#### What to run

| | value | why |
| --- | --- | --- |
| roster | `shandalar`, 55 decks | the variety the fit has to generalize over |
| matchups | 200 | a sample, since 1,485 pairs is quadratic and no more decisive |
| games a matchup | 50 | 10,000 games -- about six days at the measured Shandalar rate; see the review above |
| nodes | 2,000 | the budget the decided-rate work settled on |
| stride | 2 | every second searched decision of each seat |

Ten thousand games is the number to run first, and not because it is
enough. It is the smallest corpus at which
[the learning curve can be read at all](#what-scale-this-program-has-actually-been-running-at-22-september-2026),
and the curve's slope is what decides whether to spend the six days that
100,000 costs. Fit at 2,500, 5,000 and 10,000 games against one held-out
split and look at the shape, not the endpoint.

#### What to fit, and in what order

The **residual** first. It has least to learn, since it corrects a strong
prior rather than replacing it, and it already plays best of the fits at
0.403. If the data story is right it is the first thing that should
improve with scale, and if it does not improve at four times the data
then scale is not the binding constraint and the basis is.

Then the ranked residual, which is the combination the corpus could not
support before: ranking needs the theory's counts for the position each
candidate reaches, and the capture records the candidates' slots but not
those counts. That is the next format change, and it is deliberately not
in this one — it should be made when the ranked residual is the thing
being fitted, not speculatively.

#### Gates, in the order they cost

1. **The screens**, minutes: the correction beats its base on held-out
   matchups, and still does with the identity families dropped. A
   correction whose whole gain is deck recognition has already failed.
2. **The tactical benchmark and a depth-one arena**, minutes to an hour.
   Neither is a gate, both are cheap, and the benchmark's lesson from the
   attack term is that a large movement on a rare situation means little.
3. **A paired arena on the Shandalar roster**, two hours, clear of 0.5.
   The only measurement that has ever tracked play.

And one prior to hold while reading all of it: at 10,000 games this is
still two orders of magnitude below where self-play value learning is
known to work. A fit that merely stops losing is the expected result and
would be the first good news the programme has had.

### A tactical fix that measured perfectly and bought nothing, 22 September 2026

The Shandalar roster made a fifth offline measurement possible and it
failed like the other four, but more sharply, because this time the
intervention worked perfectly on its own terms.

On positions where a forced win exists, the hand-written evaluator took
**4 of 20** against a 0.586 baseline. The mechanism was plain once looked
for: at the declaration no damage has happened, the board is otherwise
unchanged, and the only difference from declining is that the attackers
are tapped, so attacking read as strictly worse than not. `MagicView`
carries the combat, so a term for the power a seat has declared that no
blocker is assigned to needed nothing new exported.

One term took the benchmark from **4 of 20 to 19 of 20** on the new
roster and from 2 of 11 to 11 of 11 on the old one, past the learned
model's 0.850. Against the identical weights with that term zeroed:
0.950 against 0.200.

**The arena came back 0.504 [0.478, 0.529]** over 133 decided games of
154, fifty-five wins to fifty-four. The term was reverted.

That interval is worth reading carefully rather than as "no separation".
It is far tighter than the cross-evaluator arenas above -- plus or minus
0.026 against their 0.07 -- because a paired arena comparing two
evaluators that differ by one term is mostly ties: same decks, same
shuffles, and the same choices wherever the term does not move the
argmax, and a tied pair contributes no variance. So this is a real bound
and not an absence of one. It excludes any gain above about three points
of win rate.

#### What it does and does not say about leaf values

It says this change did not pay. It does **not** say leaf values do not
matter, and the arenas above settle that in the other direction:

| | paired score |
| --- | ---: |
| generation three, fitted from scratch | 0.362 [0.287, 0.431] |
| the theory with a fitted correction | 0.403 [0.332, 0.474] |
| the theory with the attack term | 0.504 [0.478, 0.529] |

Replacing the leaf value costs a third of the win rate, decisively. The
leaf value matters a great deal. What separates the first two rows from
the third is **how often the difference is reachable**. A fitted value
differs from the theory at nearly every decision, so its deficit
accumulates over a whole game. The attack term differs only where a
declaration is on offer and the static ordering of those declarations
decides something -- and at depth four the search resolves the damage
itself, so it usually decides nothing. Of 875 positions the harvest
attempted, 39 held a forced win.

The lesson is about the instrument, not about leaf values. The tactical
benchmark is ground-truthed and fast and it measures a **rare**
situation, so a large movement on it is compatible with no movement in
play. A screen needs frequency as well as truth: what is worth measuring
is not only whether the evaluator is wrong, but how often being wrong
there changes the move the search takes. None of the five offline
measures has weighted its positions by that, which is the most likely
reason all five have misled.

### The pilot and its controls, 23 September 2026

Before a corpus large enough to invest in, the harness got controls with
known answers, and a pilot ran capture, training and arena end to end on
the Shandalar roster. The pilot's job was to find out what the pipeline
cannot yet be trusted to show. It found four things.

**The arena can tell sides apart.** `controls` played sixteen matchups a
pair each at 1,000 nodes, 88 to 94% of games decided:

| control | result | verdict |
| --- | --- | --- |
| mirror: material against itself | 0 uneven of 14 complete pairs | pass |
| blind: every position scored alike, against material | 0.150 [0.050, 0.267] | pass |
| ladder: material at 250 / 500 / 2,000 nodes against 1,000 | 0.531 / 0.500 / 0.429 | **fail** |

The mirror says the pairing is exact and play deterministic; the blind
side says a player that cannot read the board loses clearly. **The ladder
runs backwards**: more nodes did not make material stronger, and at twice
the budget it scored 0.429 [0.321, 0.500]. The intervals are wide at this
size, but the direction is the finding. If a deeper search does not beat
a shallower one with the same evaluator, what decides these games is the
evaluator, and a deeper search mostly finds more of its mistakes to
exploit. Evaluator quality is where the upside is, and it is also where a
search is most exposed to a bad one.

**The capture works and is slow.** 80 games on 24 threads in 80 minutes:
59 decided, 12 standoffs, 7 cut off by the clock, 2 faulted. 14,516
samples in 9.7 MB; peak resident memory 7.6 GB across the workers. About
a game a minute on half the machine puts a hundred thousand games at
roughly 800 hours on all of it at 1,500 nodes. Worse for labels: **46.8%
of searched decisions completed no ply**, falling back to a partial first
ply or one static evaluation of each candidate, so almost half the
positions carry no search value at all.

**Offline loss chose the wrong model again, and the invariants did not.**
Trained on the pilot's 78 games:

| model | held-out loss | arena against material |
| --- | ---: | ---: |
| constant predictor | 0.6932 | |
| linear from scratch | 0.7014 | |
| linear, characteristics only | 0.6679 | 0.150 [0.087, 0.213] |
| material with a fitted correction | 0.6388 | 0.263 [0.191, 0.342] |
| the theory with its weights refitted | **0.5287** | 0.206 [0.125, 0.287] |

The best offline model by a wide margin lost four games in five. The new
`invariants` mode, which holds each evaluator to properties that follow
from the game on positions real games reach, predicted it:

| evaluator | own life +3 | opponent life -3 | land drop | perspective |
| --- | ---: | ---: | ---: | ---: |
| material | 0% | 0% | 26.8% | 0% |
| refitted theory | 0% | 0% | **72.5%** | 0% |
| material with correction | 51.8% | 38.1% | 10.2% | 42.5% |
| characteristics only | 47.1% | 41.9% | 39.2% | 43.5% |
| from scratch | 65.9% | 51.3% | 36.3% | 47.6% |

(Percentages are how often the property broke; perspective, a position
good for both players at once, is reported rather than required.) The
refit learned what the player generating its data did -- it held lands
rather than played them -- which is exactly how an evaluator fitted on
board features elsewhere looked sound offline and lost every game of its
arena. The learned linear models do not even know that more life is
better, which 78 games cannot teach them. And the hand-written theory
itself breaks the land drop a quarter of the time: a card in hand is
worth 80 and a land past the sixth 15, so it prefers to hold a seventh
land. Whether that is a defect is a question for an arena, and the
section below answers it: it is not.

**Self-play still reaches engine faults** at one to three percent of
games. Of the two the capture found, one is fixed: a defender ordering
the preventions on its creature could never complete the attacker's
damage assignment. Still open: a live `EventApply` fault, where an upkeep
trigger's resolution leaves an effect holding a reference to an object
that no longer exists, which the arenas hit four more times; and single
`Characteristics` and `DecisionRouting` faults inside the search.

What this says about the next step: not a larger corpus yet. The labels
need the search to complete a ply far more often than half the time, and
any fitted model has to pass the invariants before an arena is spent on
it -- the pilot shows they catch what held-out loss misses.

### After the pilot: faults, the horizon and the land drop, 23 September 2026

**Every fault the pilot and its arenas reached is fixed**, each with a
compliance case that fails without the fix:

| fault | cause | seen |
| --- | --- | --- |
| damage assignment after a prevention order | the attacker's assignment re-ran as the defender's command | forest-dragon / troll-shaman |
| live `EventApply` on a pass | Wall of Dust restricted a creature that had since died | arzakon / sorceress |
| live `EventApply` on a pass | a departed Shapeshifter's snapshot still named itself as live | arzakon / sorceress, great-druid |
| `Characteristics` in the search | Disintegrate's exile rider asked a departed target its type | crag-hydra / winged-stallion |
| `DecisionRouting` in the search | an unpayable Leviathan sacrifice was declined, then checked as a payment | mind-stealer / sea-drake |

Chasing them also turned up three restrictions sharing one rule tag, so
a creature Wall of Dust stopped from attacking could also not be blocked
by Walls and took damage nothing could prevent. Arena games now record a
faulting game's state and `replay_fault` reproduces a search fault from
it in a second.

**The search's horizon was costing strength and labels.** The step
horizon charges depth only when a decision moves the game to a new step,
so a first ply is every sequence of decisions to the next step, and on a
busy board the search completed none. Counting the horizon in decisions
instead, on the same sixteen games:

| horizon | no ply completed | a searched decision |
| --- | ---: | ---: |
| game steps (what plays) | 30.7% | 1,982 ms |
| decisions | 3.2% | 1,198 ms |

and material counted in decisions **beat** material counted in steps,
**0.628 [0.551, 0.705]** over 39 paired matchups, 90% of games decided.
The step horizon was introduced so an idle announcement could not push
the opponent's attack past the horizon; this says that on the Shandalar
roster its cost is larger than what it protects. It is the largest
strength difference this program has measured, it is free, and it also
repairs the labels a capture records. Nothing that plays has been
switched.

**The land drop, and what the invariant is worth.** Pricing a land in
hand as a card makes holding a seventh land worth 65 more than playing
it, and the invariant flags material one time in seven. Two fixes that
never break it both lost to the theory that does:

| a land in hand priced at | land drop broken | arena against the old theory |
| --- | ---: | ---: |
| 10, always | 0% | 0.444 [0.396, 0.486] |
| 85 among the first six lands, 10 past them | 0% | 0.424 [0.368, 0.472] |

The first also made a kept hand read worse than a mulligan to unseen
cards, and the bot mulliganned good hands; the second fixed that and lost
anyway. Holding a land is worth more on this roster than the theory's
own arithmetic says: Mind Twist, Hypnotic Specter and the random discards
make a land in hand a card that protects a spell, and a hand of unknown
cards keeps an opponent guessing. The change was reverted, and the land
drop is now reported rather than required. It still caught the refit,
which broke it three times in four and lost four games in five; a rate
that high is worth distrusting, a rate like the theory's is not.

### Self-play from the player view, 25 September 2026

**Every seat now plays from the player view the match exports to it**, the
one [bot-view contract](player-view-unification.md#bot-view-v1-milestone-before-strength-work)
a client renders. At each decision a seat is not forced into, the host
builds the actor's view, it crosses the wire codec, and the search reads
only that: the view's recipient graph and knowledge, the decision it has
in progress, and the lists the match discloses. Its steps bind back to
commands through the projection that issued the view's handles. Captured
features are read from the views. Until now the arena and the capture
searched the live game with every hidden card fixed, because recipient
roots could not stand at the positions these decks reach; the omniscient
search remains as a control behind `VIZIER_OMNISCIENT`.

Self-play is a public-list match. A search over an undisclosed list needs
a calibrated prior over unknown compositions, which the view path still
refuses; the seats' evaluators read no list, as before.

Getting there took four fixes, each found by a probe and each with a
regression test:

| failure | cause |
| --- | --- |
| roots refused 15 of 28 probe games | every death of the turn is a history snapshot, and a root rebuilt snapshots by replay; a creature that died enchanted, pumped or in combat -- two that traded name each other -- cannot be replayed. Roots now install a snapshot as recorded. |
| the first land each seat played was refused | a view's handles were bound through a second traversal that numbers objects its own way; they now bind through the view's projection |
| a search that completed no candidate returned nothing | the belief search now offers the static choice the omniscient search's caller already makes |
| a memo panic, and a target chosen with no target prompt | a root's bindings and a rules key that labels identities keyed two routes to one board alike, one of which had made a root-bound object anew; the key records whether each binding is live |

Measured over the monster roster, two games a matchup, material on both
seats, 6,000 nodes, forty turns and an hour a game, the two runs side by
side on one machine:

| | omniscient | player view |
| --- | ---: | ---: |
| decided | 45 of 56 | 43 of 56 |
| cut off | 11 | 11 |
| failed | 0 | 2 |
| searched decisions | 12,240 | 11,752 |
| cost of a searched decision | 4,994 ms | 5,067 ms |
| static fallbacks | 12.4% | 6.3% |
| median turns | 18 | 19 |

A searched decision costs the same: the view and its world are built in
a few milliseconds against seconds of search. The two failures are one
recipient-graph gap: Cockatrice's block trigger on the stack captures the
creature it will destroy as a live object, which the export's trigger
capture check rejects. It belongs to the graph-coverage work and fails
loudly rather than falling back; [the open gaps](player-view-open-gaps.md)
record it.

The arena's controls, one pair a matchup at 1,000 nodes with both seats
on their views, all pass with no game in error: the mirror has no uneven
pair of 26, a blind evaluator scores 0.009 [0.000, 0.027], and the node
ladder runs the right way -- 250, 500 and 2,000 nodes against 1,000 score
0.411, 0.438 and 0.537 -- where the omniscient pilot's ran backwards.
Between 89% and 98% of each comparison's games reached a result.

### Hard positions and the depth a search reaches, 26 September 2026

A searched decision often finished no ply at all. Under the step horizon a
player's own announcements within a step cost no depth, so a board of
repeatable abilities -- Firebreathing and Balloon Brigade pumped in an
upkeep, a sampled opponent instant in reply -- could spend any budget
without leaving the step. Every self-play seat now counts its horizon in
decisions, and orders an announcement by the board it leaves rather than
after settling its stack. Each change played even in the arena, 0.486
[0.426, 0.546] and 0.500 [0.464, 0.536], and together they took a
searched decision from 4.8 s to 1.0 s with no search left without a ply.

**A corpus of hard positions.** `VIZIER_HARD_POSITIONS=DIR` keeps every
search cut off before its second ply, or slower than `VIZIER_HARD_SECONDS`
(8 s), as a state snapshot and an index line carrying the command that
replays it in the game's own sampled world. A 120-matchup Shandalar probe
kept 914. `scripts/bench-hard-positions.sh LIST [BINARY]` replays a list
of them and summarizes the depth each reached. The benchmark is the 72
earliest positions that stopped at depth 1 or below, or were slowest; 60
positions collected after it hold the changes out.

Tracing where each such search spent its nodes named one cause at a time:

| position | where the nodes went | change |
| --- | --- | --- |
| a turn-9 attack, depth 0 | 5,998 of 6,000 in the next upkeep's Land Tax, a pick among identical basics, three deep | one answer for alike candidates of a single object choice |
| a turn-13 upkeep, depth 1 | mana abilities tapped on their own, once a color, at no horizon cost | left out: the payment that spends the mana taps the source |
| every search | past the horizon it announced every spell to leave each out | only quiet decisions enumerated there, about twice as fast |
| every search | listing abilities planned each one's best payment to discard it | whether any plan pays; casting timing before a board scan |
| wide attacks | blocks are enumerated without a position, so nothing ordered them | history ordering: the action best elsewhere first |
| a turn-11 attack, depth 1 | two Lifetaps' six alike triggers in 720 orders | triggers of one class ordered as one |
| a Land Tax upkeep, depth 1 | three picks of three kinds in 27 orders | cards chosen one at a time in one order |
| a turn-39 board | about twenty forced passes an edge, each read from a full view | a lone pass offer found without a view |

The merge of alike candidates first went by definition in any zone the
view lists, and the view lists the battlefield: a tapped and an untapped
copy were one answer to a sacrifice. Permanents now merge only by class,
and a class also holds the owner, whether the permanent has been
controlled since its controller's turn began, and whether a spell or
ability on the stack or the announcement in progress names it.

On the benchmark, at the same median time a search took before:

| | median depth | depth 2+ | 3+ | 4+ | median time |
| --- | ---: | ---: | ---: | ---: | ---: |
| before | 1 | 15 | 13 | 4 | 7.9 s |
| after, 6,000 nodes | 2 | 50 | 31 | 22 | 3.5 s |
| after, 12,000 nodes | 3 | 62 | 44 | 30 | 6.6 s |

Of the 60 held out, depth 3 or more rose from 30 to 46 and depth 4 from 3
to 18 at the original time. The default roster's probe decided the same
27 of 28 games with no static fallback, at 691 ms a searched decision
instead of 1,017 ms. Four is the browser opponent's depth cap; lifted
with `VIZIER_POSITION_DEPTH`, some benchmark positions reach 7 to 10 on
6,000 nodes.

**Depth on hard positions did not show in results.** The arena, one pair
a matchup shuffle four times over the roster with the view path on both
seats, scored 6,000 nodes against 3,000 at 0.505 [0.493, 0.520]: nearly
every pair split, each seat winning the game the shuffle favoured. The
6,000-node seat spent only 11% more search time, because most decisions
finish at the depth cap long before either budget; the hard positions are
a small share of a game's decisions. Playing out only the first four
quiet moves past the horizon (`VIZIER_QUIET_WIDTH`, `#q4`), which took
the benchmark's depth 2 from 46 to 58 searches, scored 0.502 [0.489,
0.516] and cost 28% more search time: a truncated node proves nothing, so
searches that had ended on a proven line ran on. It stays off.

**The depth cap is what binds.** With both seats at 6,000 nodes, a cap
of 6 (`#d6`) against the browser's 4 scored 0.551 [0.509, 0.596], 116
wins to 95 with 10 drawn, the first of these comparisons to separate. The
two seats spent the same search time, 42,011 s and 42,747 s: a deeper cap
costs nothing where the budget is shared, and what the budget buys is
reaching it. Raising the browser opponent's cap is the next decision.

A cap of 8 against 6, at 4,000 nodes, scored 0.487 [0.446, 0.529]: the
gain stops at 6. At depth 6, 16,000 nodes against 6,000 scored 0.532
[0.495, 0.568] for a quarter more search time. At 4,000 nodes the
native time of a searched decision, and how often a search reaches its
cap, measured over 56 self-play games a cap:

| cap | median | p95 | p99 | reaches cap | budget binds |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 0.18 s | 2.6 s | 3.3 s | 89% | 10% |
| 6 | 0.64 s | 3.8 s | 5.4 s | 73% | 25% |
| 8 | 1.40 s | 3.0 s | 4.4 s | 52% | 45% |

The recipient search compiled to WASM returns the native bytes and, over
582 searches captured from `recipient_versus_v8`, takes 1.1 to 1.25
times as long (native p95 2.8 s, WASM 3.1 s), so a browser deadline can
be set from native time with little margin.

**A leaf scored before a scheduled event.** A quiet position was scored
as it stood, and one before the end step does not show what the end step
takes: Ball Lightning cast after combat scored as a 6/1 for three, and a
one-ply search cast it; a creature pumped by Celestial Sword scored
nearly as well as an unpumped one. A position now needs completing, as a
pending stack or combat does, while a delayed trigger is due at this
turn's end step or end of combat, or while a permanent that arrived this
turn has an end-step trigger; both are one-shot, so the playout ends,
and a permanent's recurring end-step trigger is left to the evaluator.
On the Shandalar roster, where such cards are played, it scored 0.532
[0.505, 0.564] against the search without it, for a tenth more search
time; on the default roster, where they are not, 0.495 [0.477, 0.509].
A response to such an event -- an instant cast in the end step to save
the creature -- is still an announcement a search past its horizon does
not make.

Three changes measured and were not kept. Charging no node for a lone
quiet move past the horizon bought depth only as a larger budget would,
at the same cost. Keying no position past the horizon made a node a
third cheaper and lost more depth than the time bought. Pruning damage
assignments that overkill one blocker while another survives is unsound
here: lethal damage ignores prevention, regeneration and damage
replacement, and the pool of Shandalar cards has all three.

What still limits depth is width a rule cannot prove away -- every block
of every attack -- and on the largest boards the engine's own
transitions: state-based actions, staging and completing a command. The
probe that built the corpus also failed 56 of 120 games on recipient-view
and root gaps over the wider card pool, recorded for the view work.

## Stages to winning performance

Winning means three bars in order, each measured by the paired arena with
a bootstrap interval, never by a raw win count.

1. **Parity.** The interval on the paired score against the material
   evaluator contains 0.5.
2. **Ahead.** The interval lies entirely above 0.5.
3. **Shipped.** The learned evaluator beats the V2 policy in the browser
   duel harness by more than the current search does, against the
   recorded 9 in 20 on white and 14 in 20 on green, and the puzzle sweep
   still solves 22 of 24 so nothing was traded away for it.

The stages below are ordered by what the first run measured, not by
appeal. Each states its gate, and a stage that misses its gate is
evidence about the next stage rather than a step to repeat harder.

### A. Label a position by the search, not only by the game

Built, and its gate is met; see the second run above. The one defect
that explains the first result. Capture the search's backed-up
root value at every decision, which the search already computes and
throws away, and train against the MuZero-style blend the plan already
names: y_n = z at the terminal and y_i = λy_{i+1} + (1−λ)h_i above it,
λ near 0.9. Every position then carries a target that differs from its
neighbours, which is the gradient the model never had.

Two details matter. The backed-up value must be mapped out of
[`SearchScore`] into a probability by a fitted logistic link rather than
a chosen constant, or the target carries the material evaluator's scale
into the fit. And a value from an interrupted search is not a value: it
is recorded as absent, not as zero.

Gate: the largest weights stop being card identities, and held-out
matchup loss falls below 0.60. Neither is a strength claim; both are
necessary before a strength claim is worth measuring.

### B. Price identity as a correction, not as the signal

Built. The control is worse than the full model, so identity stays;
see the second run above. Even with a per-position target, a card
identity seen in five games will overfit. The families are not equal and should not be regularized
equally: characteristic families generalize across decks and identity
families do not.

Fit with a per-family penalty, shrunk by how often a slot was seen, and
run the control the plan has argued for throughout: refit with the
identity families removed entirely and compare held-out matchup loss and
arena score against the full model. The ablation machinery already does
this per family; the control is the same machinery with four families
dropped at once.

Gate: the characteristics-only model is not worse than the full model on
held-out matchups. If it is better, identity is costing generalization
and stays out until a corpus large enough to support it exists.

### C. Make the measurement decisive before trusting it

Done; the gate is met at 83%. In the first run 105 of 167
arena games were unfinished, so two thirds of the measurement
was discarded and only 16 pairs were complete. A comparison that throws
away most of its games is weak whatever it reports, and the same games
are the ones a capture needs for labels: the decided rate is the
multiplier on every training generation.

The games do not stall, they are cut off. They reach turn 15 to 20 at the
wall clock, because a wide board costs seconds a decision. Three things
to try were named, cheapest first, and all three have now been tried.

Raising the per-game clock from 300 to 1,800 seconds took the capture's
decided rate from 35% to 52% and the arena's from 37% to 56%. Scoring a
standoff rather than discarding it separated two events the first arena
had conflated: a game that reaches the turn cap with both players alive
is a result both evaluators reached under the same cap and scores a half
each, while a game the clock cut off mid-play is a measurement that
failed and scores for neither. Standoffs are rare, two of 224 captured
games, so almost every discarded game is genuinely the clock.

The profile says the rest is the node, not the evaluator: on
`search_node_bench`'s wide board `expand` costs 206 µs a node inclusive
over 492 lookups, `legal_actions` 122, `advance_forced` 115, `context`
108, `project_with` 88, and `transposition_key` 73 with no lookups at
all. No leaf evaluation is in the top twenty-five. Making that cheaper
belongs to [the representation work](bot-state-representation.md), and
this plan's remaining lever is the node budget: 4,000 nodes a search is
what the capture spends, and a lower one buys finished games at the cost
of a worse label.

The budget that meets the gate was measured rather than chosen, because
the obvious lever is a trap. Lowering the node budget does raise the
decided rate, but it raises it by turning decisive games into standoffs:

| Nodes | Clock | Cap | Games | With a winner | Standoff | Cut off | Decided |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4,000 | 1,800 s | 45 | 224 | 115 (51%) | 2 | 106 | 52% |
| 2,000 | 1,800 s | 45 | 56 | 28 (50%) | 6 | 22 | 61% |
| 500 | 1,800 s | 45 | 56 | 19 (34%) | 29 | 8 | 86% |
| 2,000 | 3,600 s | 40 | 56 | 28 (50%) | 18 | 10 | 82% |

Halving the node budget bought nine points, because a decision costs its
enumeration and its projection whatever the search budget is and the
number of decisions in a game does not change. Dropping to 500 nodes
cleared 80% and cost a third of the decisive games: an arena of mostly
half-points is decisive-looking and has less in it, which is the
opposite of what this stage is for. What the low budget did show is that
the games being discarded were heading for a standoff rather than a
result, which is why letting them arrive is the right fix.

So the clock carries it, and the cap is tightened on evidence. Across
392 captured games at three budgets no game that produced a winner ran
past turn 36 and the median was 16 to 20, while every standoff sat
exactly on the cap wherever the cap was. Forty keeps four turns of
headroom over the longest decisive game ever seen and spares five turns
of the widest and most expensive play in every game that was never going
to resolve. Both are now settings of a batch rather than constants of
the program, `VIZIER_LEARN_SECONDS` and `VIZIER_LEARN_TURNS`, because the
decided rate is a function of all three and a run has to be able to say
which it used.

Gate: at least 80% of arena games decided. **Met.** At 2,000 nodes,
3,600 seconds and a forty-turn cap the arena decided 93 of 112 games,
83%, with 44 complete pairs of 49 where the first run had 16 of 30. What
remains discarded is the wide-board node cost, which belongs to
[the representation work](bot-state-representation.md): `expand` at
206 µs a node and `transposition_key` at 73 µs with no lookups at all,
against no leaf evaluation in the top twenty-five.

### D. Run the improvement loop

Not started, and no longer blocked: A, B and C are done. Only after A, B
and C. Regenerate the corpus with the better evaluator on
both seats, refit, and play the new fit against the previous generation
in the same paired arena. That ratchet is the reason to self-play at all,
and it works with a linear model; it is bounded by the basis, not by the
depth of the network.

Budget it honestly. The measured capture rate is 560 games in 3,003
seconds on 48 cores at 4,000 nodes, of which 35% decided. A generation of
2,000 decided games is therefore about eight hours at today's decided
rate and under three at the rate stage C targets. That ratio is why stage
C comes first.

Gate: each generation beats the one before it in a paired arena, with the
interval clear of 0.5. A generation that does not is where the basis has
run out, and the answer is stage E or a wider schema, not another
generation.

**Generation two lost, 0.338 with an interval of [0.279, 0.402] over 92
decided games of 112.** The interval is clear of 0.5 in the wrong
direction, so the gate is answered rather than merely unmet.

It did not lose for the reason the gate anticipates, and the two halves
of the measurement say opposite things. Scored on one corpus at a time,
generation two is the **better** model everywhere: 0.4809 against
generation one's 0.5320 on generation one's own corpus, and 0.6920
against 0.8370 on its own. Cross-scoring is what shows that; a fit's loss
on the corpus that produced it is not comparable with another fit's loss
on another corpus, and read that way generation two's 0.6920 against a
constant predictor's 0.6933 looks like a model that learned nothing.

So a model that predicts outcomes better plays worse. What separates the
two is that a leaf value is not asked to predict an outcome. It is asked
to **discriminate between the decisions a search is choosing between**,
and the first run already recorded that a value can be accurate and
useless at exactly that: its deck-identity weights barely varied across
the choices at hand. Generation two is the same failure in a new costume,
and the corpus is again the cause.

Stage C is what changed the corpus. Meeting its decided-rate gate meant
2,000 nodes rather than 4,000, and the effect on the labels is large:

| | generation 1 | generation 2 |
| --- | ---: | ---: |
| Rows carrying a search value | 89% | 45% |
| Search value against the outcome | 0.4634 | 0.5781 |
| Spread of the blended target | 0.3291 | 0.1885 |
| Games ending in a standoff | 2 of 117 | 56 of 167 |

A third of generation two's games are standoffs, every one of them
labelled a half, and a shallower search completes a root value at fewer
than half its positions. A corpus like that rewards a model for
predicting the base rate, which is what better calibration on an
ambiguous corpus means, and a leaf value that predicts the base rate
everywhere is exactly the one that cannot order two candidate decisions.

Two candidate faults were tested and neither holds, which narrows the
diagnosis usefully. The leaf value's score band does not saturate: over
twenty thousand positions, 0.0 to 0.1% of them clamp, so the evaluator is
not a step function. And a leaf value's **resolution**, the share of its
variation that falls between the candidates at one position rather than
between positions, is not where the learned models are weak. Measured
over 2,422 positions and 11,014 candidates from real games:

| | between | within | resolution | flat |
| --- | ---: | ---: | ---: | ---: |
| material | 275 | 15 | 0.055 | 2.7% |
| generation 1 | 41,140 | 5,071 | 0.123 | 1.2% |
| generation 2 | 26,559 | 3,171 | 0.119 | 1.2% |

Both learned models separate sibling decisions more than twice as well as
the hand-written evaluator and go flat half as often, and they lose to it
anyway. Generation two resolves as well as generation one; its smaller
absolute spread cannot be the cause, because a positive rescaling of a
leaf value leaves every minimax comparison unchanged.

So the failure is not that a learned value cannot tell the candidates
apart. It tells them apart confidently and prefers the wrong one. That
rules out the schema and the search integration and leaves the weights,
which is where the corpus acts.

The remedy this points at is not another generation and not yet stage E.
It is that **the capture and the arena want different budgets**, which
stage C settled with one. An arena needs its games to reach a result,
because a discarded game is an unpaired one. A corpus needs its positions
searched deeply enough that the backed-up value discriminates, and it can
afford to throw games away, since a cut-off game costs only the work that
produced it. Capturing at the deeper budget while measuring at the
decisive one is the next thing to try, with standoff rows weighted or
held out as the cheap second lever. Only if a corpus with that signal
still fails to ratchet has the basis run out.

One thing should be built before that, because it changes how fast every
later generation can be judged. A generation currently costs a two-hour
arena to evaluate, and the arena is the only measurement that has ever
agreed with play. The capture already searches every root and throws away
everything but the value of the best candidate; step 3 of the plan asked
for "the search's completed-depth values over the root candidates" and
that half was never implemented. With the per-candidate values recorded,
a fit can be scored offline by how well it **orders the candidates a deep
search ordered**, which is exactly what a leaf value is for and what the
resolution figures above show is not currently being measured. That turns
a generation's verdict from two hours into minutes and gives the
corpus experiments a gate they can iterate against.

#### What the per-candidate values measured, 21 September 2026

That half is now built: `minimax` returns `root_values`, the backed-up
score of every root candidate, the capture stores the chosen candidate
against one other, and `bot_learn resolve` scores any set of evaluators
over positions a real game reached. The first reading was decisive and
not in the direction the section above predicts.

| | resolution | agreement |
| --- | ---: | ---: |
| material | 0.055 | 0.825 |
| generation 3, outcome-fitted | 0.072 | 0.548 |

Agreement is the share of positions where an evaluator puts the search's
choice above another candidate. The hand-written evaluator, which has a
third of the learned model's resolution, agrees with a deep search five
sixths of the time; every outcome-fitted model sits between 0.548 and
0.591, which is a coin. That is the whole result. **Nothing in the
objective ever asked the model to rank.** Log loss against a blended
outcome asks each position to be priced correctly on its own, and a
value can be well calibrated everywhere while ordering siblings at
random, because the differences that decide a search are far smaller
than the differences the loss is dominated by.

So the fit gained a pairwise term. For each captured pair the loss adds
`rank * softplus(-(f(chosen) - f(other)))`, the standard ranking hinge,
whose gradient pushes the two apart and is zero once they are ordered.
It costs one weight-buffer update per pair and no new features.

| `rank` | log loss | resolution | agreement |
| ---: | ---: | ---: | ---: |
| 0.0 | 0.6064 | 0.072 | 0.548 |
| 0.25 | 0.6037 | 0.270 | 0.854 |
| 1.0 | 0.6098 | 0.361 | 0.868 |

It works on its own terms, and at `rank = 0.25` the outcome loss improves
too, so the ranking signal is not bought from the calibration.

**And it did not change the play.** `weights-r0.25` against the material
evaluator scores **0.362 with an interval of [0.287, 0.431]** over 82
decided games of 112, against the 0.383 [0.327, 0.444] the outcome-fitted
model scored in the same arena. The intervals overlap almost entirely.
Agreement rose from a coin to above the hand-written evaluator's and the
win rate did not move.

That is the third offline metric to separate two models that play the
same, and the pattern across all three is worth stating plainly, because
it is the finding rather than a step toward one: **calibration, sibling
resolution and best-versus-worst agreement are each satisfiable without
playing better.** Each was adopted because it was closer to what a leaf
value does than the one before it, and each turned out to be measurable
on positions where the answer does not matter.

The first guess at why was the pair. The capture records the search's
best candidate against its *worst*, on the reasoning that the widest
contrast is the cleanest signal; it is the cleanest signal because it is
the easiest question, since a search takes the argmax and the candidate
it ranked last is the one it never has to think about. So `resolve` was
changed to score the best against the **runner-up**, the comparison that
actually decides a move, over 25,125 positions and 5,505 contrasts:

| | resolution | agreement, top against runner-up |
| --- | ---: | ---: |
| material | 0.012 | 0.834 |
| generation 3, outcome-fitted | 0.030 | 0.510 |
| `rank = 0.25` | 0.163 | 0.865 |
| `rank = 1.0` | 0.240 | 0.896 |

**The guess was wrong.** The ranked models beat the hand-written
evaluator on the hard comparison as well, 0.865 and 0.896 against 0.834,
and they lose the arena two to one. Agreement with a deep search about
which candidate is best — at either end of the order — does not predict
play.

What all four measurements have in common is the one assumption none of
them tested. `resolve` drives every game with the material evaluator and
scores the others over the positions **its** play reaches, and the
corpora were captured the same way. An evaluator is only ever asked to
judge positions its own play arrives at, and a model can be excellent on
a distribution it does not generate and poor on the one it does. That is
off-policy evaluation, and every number in this section is off-policy.

Two mechanisms would produce exactly this, and both are consistent with
every reading above:

1. **Distribution shift.** The learned model steers into positions it has
   never been scored on, where its ordering is worse than the average
   above suggests.
2. **The search selects for the tail.** Minimax maximizes over the
   evaluator's *errors*, so what matters is not mean agreement but the
   worst overestimate reachable in a few plies. The learned models'
   `between` spread is 125,000 to 157,000 against material's 2,414 — fifty
   times the range in which to be catastrophically wrong once. Material's
   errors are bounded by its small spread, which is a property nobody
   designed and the fit has no reason to preserve.

Both predict that agreement measured on a model's *own* play is lower
than on material's, so `resolve` now takes `--driver`. Fifty-six games
each way, 600-second clock:

| driving | material scores | `rank = 0.25` scores |
| --- | ---: | ---: |
| material | 0.832 | 0.863 |
| `rank = 0.25` | 0.821 | **0.936** |

Higher on its own play, not lower. The first hypothesis is refuted as
stated, and the second is not reached, because the table also shows what
is wrong with the instrument: **the standard is not independent of the
thing being measured.** "Agreement with the search" compares a static
value against a 500-node search whose own leaf evaluator is the driver,
so the diagonal of that table is self-consistency and not accuracy. A
model agrees with a shallow search built on itself almost by
construction, which is exactly what 0.936 is.

That is the common defect in all four proxies, and it is worth stating
as the finding of this stage rather than as a step toward one. Log loss
scores a value against an outcome many decisions away; resolution scores
its variance; both agreement figures score it against a search that
either is the model or is the opponent it is trying to beat. **None of
them contains a standard of correctness independent of the evaluators
being compared.** The arena does — the standard there is winning — and
the arena is the only measurement in this document that has ever tracked
play. The lesson is to make the arena cheaper and more decisive rather
than to keep looking for a proxy that replaces it.

One substantive hypothesis does survive, and the measurements above do
not test it because they all look at the wrong positions. Every position
scored here is a **decision point**: the corpus captures roots, and
`resolve` scores candidates one complete decision ahead, which is another
root. A search at depth four spends nearly all of its evaluations on
positions that are not decision points at all — partially resolved
stacks, states mid-combat, the interior of a decision — and the corpus
contains none of them. Material is a hand-written theory and behaves
sanely anywhere; a fitted model has only ever been shown roots, and
minimax does not average over its leaves, it **maximizes over them**, so
one absurd overestimate deep in a line is enough to choose it. The
learned models' `between` spread is 111,000 to 157,000 against material's
634 to 2,977 — two orders of magnitude more room to be wrong once.

That predicts something specific and cheap to check: the deficit should
grow with search depth. At depth one every leaf *is* a decision point and
the model is in distribution; at depth four most are not.

| depth | paired score | decided |
| ---: | ---: | ---: |
| 1 | 0.327 [0.255, 0.403] | 92 of 112 (82%) |
| 4 | 0.362 [0.287, 0.431] | 82 of 112 (73%) |

**Refuted, and the refutation is the most useful number in this
section.** The deficit does not shrink when every leaf is a decision
point; if anything it is slightly worse, and the intervals overlap, so
depth does not matter. At depth one a minimax search *is* its evaluator —
score each candidate and take the best — so there is no horizon, no
interior position and no error for the search to amplify. What is left is
the ordering of root candidates and nothing else, and the learned model
loses that two to one.

That closes the question this section opened. The learned value orders
root candidates worse than the hand-written theory does, plainly and
measurably, and it does so while agreeing with a deep search about those
same candidates *more* often than the theory does. Both are true because
agreement with a search is not agreement with the truth: the reference
search is built on one of the two evaluators being compared, and the
positions where the two disagree are exactly the ones a proxy scored on
the reference cannot see. A depth-one arena is the smallest measurement
that judges an evaluator's ordering against winning, and it should be the
default gate for a fit from here.

The direction that follows is the one step 1 of the proposal already
named and the plan called a **graceful floor**: stop fitting a value from
scratch and fit a *correction to the material evaluator*. A residual
model that is zero at initialization plays exactly as the hand-written
theory does, so the arena stops asking "can a fit rediscover a decade of
domain knowledge from 28,000 rows" — the answer to which is now measured
four ways as no — and starts asking the question worth asking, which is
whether the corpus contains anything the theory is missing. It also makes
every earlier result reusable: the same corpus, the same targets, the
same ranking term, with the material score subtracted from the target.

#### What the first correction measured, 21 September 2026

`ResidualEvaluator` is that floor and `train` takes a base, which offsets
every row's logit by the theory's own reading so the descent is only
asked for what the theory is missing. The correction comes out sparse —
2,657 occupied slots against roughly 30,000 for a fit from scratch — and
its largest weights are life and life-difference buckets rather than card
identities.

One thing had to be got right first, and the first attempt got it wrong
in a way worth recording. A correction is fitted as a logit; the theory's
score becomes a logit only through the link the corpus fitted. Summed at
the linear model's own units one correction logit is 65,536 score units
against the theory's 467, and the sum measured a spread of 128,810 where
the correction alone spread 128,222 and the theory spread 4,492. It was a
replacement with the theory added as a rounding error, and it would have
looked like a residual in every report. A residual now carries the
conversion and the spec requires it; the sum's spread is 4,513 against
the theory's 4,501.

| | depth | paired score | decided |
| --- | ---: | ---: | ---: |
| from scratch | 4 | 0.362 [0.287, 0.431] | 73% |
| from scratch | 1 | 0.327 [0.255, 0.403] | 82% |
| **correction to the theory** | 1 | **0.403 [0.332, 0.474]** | 80% |

The best learned result the program has produced, and **it still loses**.
The interval excludes 0.5, and by construction an *unfitted* correction
is the theory exactly and scores 0.5, so the finding is not that the
floor failed to hold — it held, the deficit shrank by half — but that
**the correction this corpus produces is net harmful**. That is a cleaner
statement of the problem than anything before it: the question is no
longer whether a fit can rediscover the theory, it is whether 73 games
contain anything the theory is missing, and measured this way they do
not. The held-out matchup loss says the same thing from the other side at
0.7584, worse than a constant predictor's 0.6931; 27 matchups over a
million-slot basis is a small corpus however it is penalized.

Two consequences worth keeping. First, the damage is now bounded and
dialable: `units_per_logit` scales the correction continuously, so a
residual can be tuned toward the theory rather than being all or nothing,
which is what a graceful floor is for. Second, the one combination that
would directly attack the problem is the one currently refused. The
ranking term optimizes ordering and the base supplies the floor, and they
cannot be used together, because the capture records a candidate's slots
but not the theory's counts for the position it reaches, so a correction
can only be ranked without its base — a different question. Making the
capture carry the candidates' material counts, and record the top two
rather than the widest contrast, is the change that unblocks a ranked
residual.

#### Two cheap screens, and what they agreed about

That first correction was fitted through the wrong link, in two ways that
are worth naming because both read as plausible numbers rather than as
errors. The base offset borrowed the link the *targets* use, which is
fitted on the search's backed-up value, and applied it to the theory's
*static* value; a backed-up score and a static score are both scores
without being the same distribution. And it negated the base wherever the
viewer was not the actor, copying the flip the search's value needs — but
a row's counts are read from its viewer and its label is that viewer's
result, so the theory's score and the label already agree on every row.
The negation reversed the base on half the corpus.

With the link fitted on the quantity it is applied to and the flip
removed, the correction's held-out matchup loss goes from 0.7584 — worse
than a constant predictor — to 0.6066.

That makes a **screen** possible, and a screen is the honest use of an
offline number here. Four of them have now been satisfied by models that
played worse, so a good one proves nothing; but a correction that cannot
beat the thing it corrects on held-out matchups will not beat it over a
board, and rejecting those costs minutes where an arena costs two hours.
`train` reports the base alone for exactly that comparison.

| | held out |
| --- | ---: |
| the theory alone | 0.6513 |
| theory + correction | **0.6066** |
| theory + correction, identity families dropped | 0.6849 |

Read together the two lines say one thing. The correction beats its base,
and a correction that may not name a card *loses* to it, so **every part
of the gain is deck recognition** — its largest weights are
`graveyard theirs Mountain Yeti` and its like, and 23 of the top 40 price
a named card. A deck identity is constant across the decisions at a
position, which is the first run's failure exactly, and it is why the
0.403 arena came out where it did: the correction contributed a term that
cannot order siblings and perturbed the theory's ordering while doing it.

This is the first diagnostic in this document that predicted a result
rather than contradicting one, and it cost minutes. The pair of screens —
does the correction beat its base, and does it still do so without
identity — is what a candidate should have to pass before anyone spends
an arena on it. Neither is a gate. Both are cheap.

#### A standard that is not an evaluator, 21 September 2026

`bot_search::prove` searches decision edges to terminals with **no horizon
evaluation**. When it reports a position proven, the acting seat can force
a win from it as a matter of fact, and a candidate that keeps the proof is
right while one that throws it away is wrong, with no evaluator consulted
to say so. That is the independent standard every measurement above
lacked.

`bot_learn harvest` builds a case set from it and `bot_learn tactics`
scores against one. A case stores the decks, the shuffle and the *index*
of every action taken to reach the position, so replaying it needs no
search at all — enumeration is deterministic, so a case costs engine
transitions rather than nodes. Harvesting runs the prover; scoring never
does. Eleven cases scored against five evaluators takes **21 seconds**.

Under a turn objective every proven line ends inside the turn, so what a
case measures is conversion: the win is available now, and the question
is whether the evaluator takes it.

| | v1, 6 cases | v2, 11 cases |
| --- | ---: | ---: |
| picking at random | 0.278 | 0.417 |
| material | 0.167 | 0.182 |
| generation 3, outcome-fitted | — | 0.818 |
| `rank = 0.25` | 0.833 | **1.000** |
| `rank = 1.0` | — | **1.000** |
| theory + correction | 0.500 | 0.727 |

Two independently harvested sets agree, and the effect is not marginal.
**The hand-written evaluator converts a forced win worse than chance**,
and every learned model is far better at it, including the two that lose
the arena two to one and the one whose correction was measured to be net
harmful.

Nothing here contradicts the arena. It says that the thing material is
bad at is closing, which is exactly what a theory priced in *material*
would be bad at: a lethal attack usually means feeding creatures to
blockers, and an evaluator that prices creatures above the last four
points of life will decline it. The arena says material is better overall
anyway. Both can be true, and together they are a far more useful
description of the gap than either alone — they name a specific,
ground-truthed weakness for a correction to fix rather than asking a fit
to improve everything at once.

The cost model is worth stating because the first build got it wrong. The
harvest is not an arena and must not be built like one: the prover
supplies the answers, so the play only has to reach plausible boards.
Driving at depth one instead of with a real search, keeping the capture's
wall clock, and capping *attempts* rather than only successes took a run
from 9,908 seconds for 6 cases to **355 seconds for 11**. The counters
say where the rest goes: of 875 positions attempted, 39 had a forced win
and 11 of those had a candidate that threw it away. Forced wins are rare,
so more cases means more games, and games are now cheap.

### E. Earn the nonlinearity, then the policy

Not started. A hidden layer is taken when the linear model's held-out loss has
plateaued **and** the plateau sits measurably above what a larger model
reaches offline on the same corpus. Offline is the cheap half of that
test and should be run before any inference code is written. The
measurement above removes the leaf-cost objection but not the
byte-parity one: native and WASM searches must still agree, so the
arithmetic stays integer.

The policy prior is the other half and is nearly free to try, because
move ordering cannot change an alpha-beta value. Score the enumerated
decisions and order by the score, leaving `progress(actor)` as the
tiebreak. The proof search gains most, since its edge order is currently
a board reading.

Gate for the network: held-out loss falls and the arena does not regress.
Gate for the prior: fewer nodes to the same completed depth on the wide
board, and the puzzle sweep solves no fewer than 22 of 24.

### F. Cross the shipped bar

Everything above 25 September measured against the material evaluator
on a native omniscient root, which holds hidden information fixed to
isolate the evaluator. Self-play now plays from the player view, over
worlds sampled from what each seat may know, so the arena measures the
determinized ensemble the bot plays with. What is left is the browser
budget, where a decision has 3 seconds and 4,000 nodes rather than a
native batch.

The determinized path works: roots install retained snapshots as
recorded, relations included, and self-play now plays from the player
view (see [the section above](#self-play-from-the-player-view-25-september-2026)).
What remains of it is recipient-graph coverage, which fails a game
loudly rather than playing it differently.

Gate: the three bars at the top of this section, in order.

## The one structural idea worth taking whole

MageZero's framing, "not a reinforcement learning agent in itself, but a
framework for training and managing deck-specific RL agents", reframing
the problem "from universal mastery to local optimization", fits
Adventure exactly and fits nothing else here.

Adventure is a Shandalar-style campaign, so the training environment is a
monster roster: eight Revised recipes today in
`src/content/revised-opponents.ts`, and on the order of forty if the
original game's roster is the target. Each is an authored deck over a
pinned pack whose hash is already a release identity. That is forty small
environments rather than one large one, each masterable, each already
versioned, and each with its own exact decklist. A per-deck weight set is
a small file pinned beside the policy hash the way `adventure-v4` pins
`b36cfaf5b3cee7e264ae6fc5933778869b2229c3e3d0056c1c82629c8311ea23`, and it
ships and rolls back through machinery that already exists.

Scope the learning program to that roster and do not promise it anywhere
else. The player's side stays the open half of the matchup, priced by the
fitted linear terms that transfer, with the held-out protocol above
reporting what the gap actually is rather than assuming it away.

## What this proposal does not claim

- No step here makes the bot strong. MageZero, with a full AlphaZero loop,
  reaches an estimated 13 points below a human across four matchups. The
  paper's best learned agent loses to its own hand-coded heuristic.
  Learning is not a shortcut past the horizon and coverage work the
  [search agent plan](bot-search-agent.md) is doing.
- Step 5 still rests on an unmeasured claim that the search is
  evaluation-limited rather than depth-limited. The first run did not
  test it, and a learned value that loses says nothing either way.
- Nothing here addresses the two graph-export failures (T17 and T22) that
  keep the sweep at 22 of 24, the missing card coverage, or the browser
  deadline reliability. Those belong to the plans that own them.
- A learned evaluator changes the search's answers. Every frozen fixture
  that pins a search result by bytes has to be rebaselined with its reason
  recorded, exactly as the `ExecutionMode::Search` hash removal was.
- **The first run's result is a loss, not a setback to explain away.** A
  learned evaluator that scores 0.022 against the hand-tuned one is worse
  than the thing it would replace, and the stages above are what the
  evidence asks for rather than a plan that was always going to work.
  None of them is known to reach parity.
- **Nothing here is claimed for a deck a player builds.** The program is
  scoped to a closed monster roster. Against a custom deck from the
  deckbuilder's 38,626-card catalog, the defensible claim is that play
  does not get worse, and even that holds only because the learned part
  stays subordinate to an exact search that still knows the rules.
