# Search agent plan

Status: active

11 September 2026. Review of the [bot-owned engine analysis](bot-public-state-analysis.md)
program and the concrete steps to a fast search agent that solves the
authored puzzles by search alone.

How this work is checked and measured without waiting on the full gate
chain for every change is in [iteration speed](bot-iteration-speed.md).

## Where the program stands

The [recipient engine transition](recipient-engine-transition.md) has done its
state work. Internal checkpoints continue every tracked command from bytes,
the reference graph reaches schema 25, knowledge and rights export fresh,
roots rebuild from a graph and re-export it, hypotheses sample from
knowledge, and a [negotiated envelope](recipient-checkpoint-envelopes.md)
carries all three families to a dedicated WASM artifact whose search bytes
match native. Native bots play complete games in closed loop, and the
hosted service's puzzle runtime builds authored first-main positions
through the normal reducer.

The search that runs on those roots is the V8 prototype unchanged:
determinized alpha-beta over `HypotheticalPosition`, the material
evaluator, `PrototypePolicyPosition` omissions and the reversible-planning
machinery built up in the [minimax record](bot-minimax.md). That search is
now the weak part of the program, for three reasons the puzzle sweep makes
concrete.

### Measured on the puzzle sweep

`examples/recipient_puzzles` plays the 24 authored one-turn puzzles with
the recipient bot in the human seat against a passive opponent, one world,
depth 8, 20,000 nodes and 400,000 rules-work units per search. The bot
solves 15 and cannot even search 8:

| Result | Puzzles | Cause |
| --- | --- | --- |
| Solved | T01, T02, T04, T06–T13, T15, T18, T20, T25 | |
| Unsupported choice | T03, T17, T19, T23, T24, T26 | `X` values (`view.variable`) are not search actions; the first fork after casting Fireball, Earthquake or Howl from Beyond fails |
| Unsupported choice | T16 | The block enumerator refuses declarations under a block requirement, so Lure's forced blocks stop the search |
| Not yet reached | T19, T23 | Behind `X`: Ashnod's Altar's sacrifice as a mana-ability cost, and Basalt Monolith's untap loop under Power Artifact |
| Invalid action | T22 | Atog: sacrifice payment offers are not enumerated, and `CommitPayment` ignores unpaid additional costs |
| Not found | T21 | Icy Manipulator, Triskelion: the win is about 15 protocol steps deep |

T21's first search exhausted its 400,000 work units at 6,475 nodes and
completed only depth 1; seven of its 36 searches stopped at the work cap,
and the puzzle took 146 seconds. T25 needed 39 seconds. The solved puzzles
complete depth 8 in under a second each because their decision trees are
tiny. The whole sweep searched 126,250 nodes, one transition per node, in
about 210 seconds: roughly 600 nodes per second, or under 2 milliseconds a
node, on an Intel i7-9750H with no other load. The transposition table hit
6,145 times in total.

Four of the solved puzzles (T10, T11, T13, T15) solve only because the
prototype policy's opponent-target preference is switched off for the
recipient: Jandor's Saddlebags untaps, Giant Growth pumps and Old Man of
the Sea steals, all targeting the actor's own objects. That switch is a
heuristic toggle, not a fix.

A stack sample of the sweep attributes the per-node cost to bookkeeping,
not rules:

| Cost | Share of samples | Source |
| --- | ---: | --- |
| SHA-256 | about 25% | `accept_events` computes the full canonical state hash for every accepted command; the search uses it as the transposition key |
| malloc, free, memmove | about 30% | `MagicEngine::clone` on every fork copies `state` and `initial_state`; every 8-unit work yield clones the working state into `BoundaryWork` |
| Characteristic derivation | about 10% | `project_with` builds a full presentation view (labels, previews, an AutoPay plan for every payment) once for actions and again for evaluation |
| Payment planning | about 4% | the projection's AutoPay plan, unused by search |

Rules execution proper is a minority of the time. The head-to-head harness
against V8 (`examples/recipient_versus_v8`) shares every one of these
costs on both sides and takes about forty minutes a game, so it is a
diagnostic, not a benchmark; V8's speed is not the bar.

### Why the prototype search cannot get there

1. **Search edges are protocol steps, not decisions.** Casting a spell is
   an edge; each mana source is an edge; commit, each target and cancel are
   edges. Identical lands produce factorial orderings of the same payment,
   and cancel returns to a searched position. The planning-cycle keys,
   zero-horizon costs, deferred cancellation, joint planning across worlds,
   128-frame path bound and root budget reservation all exist to survive
   that granularity. The `PrototypePolicyPosition` omissions (one source
   per basic group, one cast per definition, opponent targets only, one
   damage source, no standalone mana) exist to keep it affordable. The
   omissions are the heuristics the agent must not need.
2. **The transposition table is nearly inert.** The key includes the
   command counter, revision, event chain and command identities, so the
   same rules state reached by another order never hits. It also names
   objects by slot, so tapping one of two identical Forests and tapping
   the other are different keys. T21's first search recorded zero hits
   over 6,475 nodes. Without exact dedup, a position such as T23's Basalt
   Monolith loop is a tree, not a small graph.
3. **Budgets are in the wrong units.** Rules work is charged in 8-unit
   slices with a yield and a state clone per slice, and the puzzle harness
   caps it at 20 units per node. Depth is counted in protocol steps, so
   depth 8 does not reach a win that is four real decisions away.

The evaluator is not the problem for puzzles. A puzzle is decided by the
terminal test under the turn objective; the evaluator only orders moves.

## Target

Search over complete decisions on exact rules state, fast enough that the
puzzles fall to plain search:

- An edge is a decision the rules ask for: a complete announcement (spell
  or ability with modes, `X`, targets and a payment plan), a land play, a
  pass, an attack declaration, a block declaration, a damage assignment, or
  an answer to a prompt that is not part of an announcement.
- A payment plan chooses among symmetry classes of sources, not among
  identical objects, and is exact: it never omits a distinguishable plan.
- Transposition keys name rules state and nothing else, so equal positions
  reached in different orders merge, and identical cards in the same state
  are interchangeable in the key. Under the turn objective, puzzle search
  is a proof search over that graph: the actor's decisions are OR nodes,
  the opponent's are AND nodes, and a win must hold against every opponent
  answer.
- Ordinary alpha-beta gets the standard improvements: table and killer
  move ordering, pruning that is sound under the evaluator, and a
  quiescence search that resolves the stack, combat and forced sequences
  before a leaf is evaluated, so the horizon never cuts through an
  exchange.
- A node costs a fork, one transition and one key; none of the
  presentation, journaling or hashing production needs for a live game.
- Deterministic budgets are nodes and decision depth. Wall-clock deadlines
  belong to the host.

Hidden information keeps the current model: sampled worlds, one common
root decision by aggregate value. With complete decisions as edges, every
world takes the same edge by construction, so the coupled zero-horizon
planning is no longer needed.

## Steps

Each step has a gate on the puzzle sweep and the existing native suites.
The closed-loop native matches (`examples/bot_match_native`) check that
whole games still complete; the head-to-head harness is run only as a
diagnostic. Commit each as its own slice.

### 1. Complete the action set

Wire every production choice the semantic layer can already answer into
the search action type. `semantic_choices.rs` enumerates variables, modes,
single and grouped object choices, tap state, basic land type, text words,
mana-ability selection, sacrifice payments and undivided targets through
the production `bounded_choice_commands`; `simulation_actions.rs` predates
it and rejects most of them with `UnsupportedProfile`. Add `X` values,
modes, single-object choices, mana-ability selection and sacrifice payments
to `SimulationActionKind`, gate `CommitPayment` on
`payment_costs_satisfied`, add enumeration for damage interception,
replacement and trigger-order prompts, and let the block enumerator honor
block requirements: a blocker under one must block an attacker that meets
as many requirements as it can, as production demands.

Gate: no puzzle reports `UnsupportedProfile` or `InvalidAction`; T03 and
T22 solve; the wire codec round-trips the new kinds.

Status: done, with the enumeration in `simulation_prompt_actions.rs`.
The sweep now solves 19 of 24 against the passive opponent: T03, T16,
T19 and T24 joined the solved set. T22 no longer stops on an invalid
action; a rules fault it exposed (a payment committed after the cost's
zone changes had rewritten the pool's source references) is fixed in
production. The five that remain:

| Puzzle | Result | Cause |
| --- | --- | --- |
| T17 | Search error, `InvalidObservation` at decision 17 | The reference graph cannot export the position after Fork copies Fireball; a state-side gap, not a search one |
| T22 | Checkpoint error, `IncompleteKnowledge` at decision 9 | The reference graph cannot export the position after the sacrificed Sol Ring's mana stays in the pool as a last-known reference; a state-side gap |
| T21, T23, T26 | Searched, not found | Icy Manipulator sequencing, the Basalt Monolith loop and Invisibility with Howl from Beyond all need more decisions than depth 8 of protocol steps reaches under the budget; steps 2 to 4 |

The sweep searched 483,981 nodes in 638 seconds; T26 alone took 268
seconds over 51 decisions and T16 96 seconds, each search burning its
whole budget. The two graph gaps belong to the
[coverage ledger](bot-state-coverage.md).

### 2. Make a transition cheap

- Hypothetical engines skip the canonical hash in `accept_events`; the
  search computes its own key (step 4) and clears batches anyway.
- Run each transition with its whole work budget in one slice and read the
  work the engine consumed instead of counting slices, so no yield clones
  the working state.
- Do not clone `initial_state`, journals or idempotency records on fork.
  Hypothetical engines hold the initial state behind an `Arc` or not at
  all; only presentation origin and inventory receipts read it.
- Give `project_with` a search mode with no previews, labels, rules text
  or AutoPay plan, or replace it for search with an enumerator over engine
  state. Evaluate leaves from a projection built once per node.
- Move autotap to the client. The projection's AutoPay plan
  (`auto_pay_available`, `suggested_sources`) is computed by the
  authoritative engine for every payment view, including every
  hypothetical one. The client now has a recipient view of the game and
  a WASM engine that reads it, so it can plan its own payments from what
  it is allowed to know; the authoritative projection stops planning. The
  render model, Game ABI and client change together. The bot then decides
  separately whether it wants a plan at all or the payment-plan
  enumeration in step 3, which is what search needs.

Gate: the puzzle sweep's nodes per second, measured by the harness, rises
by an order of magnitude; native reports on the frozen V8 fixtures either
stay byte-identical or the new baseline is frozen with the reason recorded.

Status: the first slice is in. `ViewerProjection` has a purpose; a search
projection skips rules text, permanent details, target and variable
previews and the AutoPay plan, and the action context and leaf
evaluation use it. `ExecutionMode::Search` marks an independently owned
engine: committed batches carry no canonical hash and the in-flight fence
keeps every check but the state hash. Each hypothetical position keeps
the canonical hash by section and refreshes only the sections a
transition's events touched. With every fence check on the search path
skipping the hash and cast offers no longer planned, T26 alone, the same
190,218 nodes, went from 268 to 112 seconds: 1,701 nodes per second
against 711. The parallel sweep script finishes all 24 puzzles in about
two minutes of wall time at four jobs, still 19 solved. Not yet done
from this step: the whole-state clone per fork, the work-yield clones,
the fence hash computed when a command suspends, and the autotap move to
the client.

The node pass of 12 September read one search node by span. The
profiling build of `search_node_bench` (`--features
compiler,runtime-profiling`) prints, after a search, every span's
inclusive time per node, how often it was entered and how many
characteristic memo lookups it made; `search-project-loop` times one
search projection on a warm memo and `memo-loop` one memo hit; the
search line adds thread CPU seconds beside wall seconds, since the
machine is often loaded and wall time varies by half between runs, and
binaries are compared interleaved on the same board. The `wide` board is
the vanilla decks' standoff: 42 permanents, a dozen big creatures against
eighteen small ones, at a declaration. On it a node cost 1,230 us and
now 850 (both profiling builds, interleaved); T25 went from 912 to 699
us a node and T26 from 8,877 to 4,131 against the tree before the pass.
What the pass changed: the memo hands out `Arc<CurrentCharacteristics>`
(`derive_characteristics_shared`, `current_characteristics_shared`,
`derive_shared`), so a hit is a reference count instead of five vector
copies, and the memos hash with a fast multiply-fold hasher; the card
pack decodes every static restriction once and records whether any
program prohibits an expansion, permits spending mana as another kind
or modifies a cost, so a projection asks a table instead of decoding
programs per permanent and the mana scan skips whole passes; the block
oracle remembers protection grants, source colors and the
must-be-blocked-by-all answer per object; a permanent's class hashes
its values rather than their debug text; the rules key signs entities
with the fast hasher and keys with one `SipHash` stream beside it,
where it had two `SipHash` streams for both; the engine shares its
initial state behind a lock instead of cloning it on every fork; a
decision enumeration builds the battlefield map once for all its mana
activations; the declaration actor is read from a search projection;
and the mana scan reads the characteristics it already derived. Per
node the projection is now about 30 percent (two thirds of it fresh
derivations after the transition renewed the memo, the rest the warm
walk of 42 permanents four times over), the transition 24 (the
state-based pass derives every permanent again, staging one priority
event costs 45 us), the transposition key 17 (four walks of the state
for the labels and one for the key), the fork 4, the bindings 4. Those
are the next cuts: keep derived characteristics across a transition
that cannot change them, stage an event without a full index pass, and
label the key from the previous node's labels. The puzzle sweep on the
gate host solves 22 of 24 where it solved 20: tutorial-23 in 7.5 s where
it ran out of decisions after an hour, tutorial-26 in 5.6 s where it
failed, tutorial-21 in 3.8 s from 96, tutorial-25 in 1.8 s from 16; the
two left are the observation and knowledge errors of before.

The representation pass of 13 September took the next cuts as [a plan
of its own](bot-state-representation.md), each step a commit with a
counter test and a bench pair: the four index caches sit behind shared
pointers, so a fork rebuilds none; the memo inherits across a
transition by what the journal says the event changed (one object's
record, cursors alone, or anything) and by what each derivation read
(its own object alone, or the board), so a pass derives nothing where
it derived 126 characteristics, and under a Crusade too; the key sink
gathers one buffer and hashes it once, and ranks are binary searches;
a transaction whose events changed cursors alone skips the state-based
check it would find empty; the sections a search never writes (the
component lists, arenas, participants, snapshots, schemas, rules,
bindings and decks) are shared and copied on write, so a fork went from
228 allocations to 17 and from 33 to 8 microseconds; and the payment
memo's answers inherit across cursor changes as characteristics do. On
the wide board a node went from 783 to 506 microseconds unloaded and,
interleaved against the tree before the pass under load, from 1,360 to
827; T26 from 3,345 to 2,410; T25 from 1,263 to 942. The verification
guard caught one stale entry on the way (a mana unit records the event
that produced it, a cursor), in seconds, on the bench. The gate chain and the sweep on the host passed
once at the end: 22 of 24 as before, tutorial-23 in 5.9 s from 7.5,
tutorial-26 in 4.0 s from 5.6, tutorial-21 in 3.1 s from 3.8,
tutorial-25 in 1.4 s from 1.8, the two left the observation and
knowledge errors of before; a standing duel batch of 20 a seat finished
every game, white 8 and green 11, decisions at a median of 17 to 19 ms
and a maximum of 2.6 s.

### 3. Search complete decisions

Replace protocol-step edges with decision edges in the production adapter:

- An announcement candidate drives the engine through cast or activate,
  modes, `X`, targets and payment on a scratch fork and yields the settled
  child. Enumeration is a depth-first walk of those prompts with dedup on
  the child's key. Cancellation is never an edge.
- Payment plans enumerate over symmetry classes. Two sources are in one
  class when their rules-relevant state is equal: definition, controller,
  tapped state, counters, attachments, damage, controlled-since and the
  mana they can produce. Reuse the production `payment_search` grouping
  where it certifies that. Plans differ by which classes and how many of
  each; order within a class is canonical, and order across distinguishable
  mana kinds is kept where generic costs could leave different residues.
  Overpayment plans stay enumerable, since floating mana is sometimes the
  point (T23).
- Standalone mana activations remain edges, deduped by key, so loops such
  as Basalt Monolith with Power Artifact are explored as new states rather
  than pruned.
- Combat declarations and damage assignments are already whole decisions.

Then retire what the old granularity needed: `planning_cycle_key`,
zero-horizon costs, `payment_cancel_deferred`, joint zero-horizon planning,
`MAX_SEARCH_PATH`, first-horizon root reservation and every omission in
`PrototypePolicyPosition`. Keep the policy's orderings only as move
ordering. Prefix replay for pending decisions stays, expressed as the
partial decision already announced.

Gate: T21 solves; every puzzle that solved before still solves with the
policy wrapper removed; the closed-loop native matches complete.

Status: the decision edges are in. `HypotheticalPosition::decisions`
enumerates complete decisions: an announcement with every prompt answered
and its payment planned over certified source classes, in nondecreasing
handle order, ending at the committed position; cancelling is never an
edge; a standalone activation of a certified fixed basic source is
skipped unless that source is targeted on the stack, since the same mana
is reachable through a payment plan. `DecisionPosition` searches those
edges with no policy wrapper, every edge costs one unit of horizon, each
transition runs as one work slice charged one unit, and deepening stops
once the root is decided in every world. The search response carries
each decision as a plan beside its first step. The sweep at one world,
depth 8 and 20,000 nodes solves 18 of 24 against both opponents: T21,
T23, T25 and T26 are not found, T17 and T22 still fail in graph export.
T25 solved on protocol-step edges and no longer does: its first search
stops at depth 1 after 11,523 nodes because horizon completion at depth
zero expands every response to the pending spell, a full-width search
under the stack, so each root's reserved share of nodes runs out before
depth 1 completes. T21 takes 248 seconds against the passive opponent and
433 against the searching one without finding the line. T26 alone takes
140 seconds for 63,060 nodes, 451 a second, with 2,195 table hits; its
first search hits the node cap at depth 2. The step's gate is not met;
the quiescence search and the exact table key in step 4 are what the
failures ask for. Still to retire from this step: `planning_cycle_key`,
zero-horizon costs, deferred cancellation, joint zero-horizon planning
and `PrototypePolicyPosition`, which the prototype policy search still
uses.

### 4. Exact keys and graph search

- Define a rules-state key: the canonical encoding minus revision, event
  sequence, event chain hash, command and decision identities, journals and
  batch cursors. Everything the rules can read stays, including
  timestamps. Under-merging is safe; over-merging is not, so start
  conservative and widen only with a twin test that continues both states
  through the same commands and compares complete outcomes.
- Make identical cards interchangeable in the key: within a zone, encode
  objects in a canonical order of their rules-relevant state rather than
  by slot, so two Forests with one tapped hash the same whichever is
  tapped. This is the same symmetry the payment plans use, applied to the
  whole state, and the twin test covers it.
- Key the transposition table by it, with no ancestor-set commitment once
  cycles cannot arise from planning steps.
- Add the puzzle proof search: depth-first over decision edges inside the
  objective's turn, AND at opponent decisions, OR at the actor's, with the
  table recording proven and refuted states. Report the winning line.
- Improve ordinary alpha-beta: iterative deepening ordered by table move,
  killer and history moves, then cheap static order (lethal first, pass
  last); a quiescence search that keeps going through a nonempty stack,
  declared combat and forced continuations and evaluates only quiet
  positions, replacing the horizon-completion hint; and pruning that is
  sound for the evaluator, such as skipping dominated payment plans and
  futile last-ply moves under the turn objective.

Gate: all 24 puzzles solve against the searching opponent, each in under
ten seconds native, with `PrototypePolicyPosition` deleted; the twin test
passes on positions captured from the puzzle sweep and the closed-loop
matches; the WASM replay of captured searches stays byte-identical to
native.

Status: the first slice of this step is in. The state encoders write
through a `StateHasher`; the canonical hash is byte for byte what it
was, and a rules key reads the same walk with identities as labels:
cursors and the event chain dropped, event provenance masked, the
timestamps the rules order effects by ranked, a tap epoch read as how
many effect creations it follows, controlled-since as whether it
precedes the turn, components, objects, effects, relations and snapshots
labelled by two rounds of signature refinement over their content and
what refers to them, and unordered regions, the mana pool and payment
records read as multisets. Two Sol Rings with one tapped key the same
whichever is tapped, and a bisimulation test checks that positions with
one key offer the same decisions to the same keys. The search evaluates
only quiet positions, propagates proven values and reuses them at any
depth, and stops deepening once the root is proven. The node bench then
put the cost in the engine, not the search, and the engine changed:
derived characteristics, the payable range of `X` and the payment
questions are remembered under a state content epoch that every mutation
renews and a clone shares; payability runs the payment search to its
first plan; a payment plan offers only sources whose mana pays something
remaining; a search engine's cursors record no fence hash; and the
hypothetical position no longer refreshes a Merkle hash per transition.
A second pass took the rest of what the search never needs: a
disposable transaction keeps no inverse and no event chain, trigger
collection consults the card before deriving characteristics, the mana
unit of an activation, the static cost sources, the spend permissions
and the available mana abilities are remembered under the epoch too,
enumerated children move into their edges, and a search projection of
the viewer's own announcement skips the offers. Sharing the initial
state behind an `Arc` waits on a `Sync` state, since the effect index
caches are `RefCell`s. On the bench, best of three, one enumeration of T25's
decisions fell from 346 to 26 milliseconds, of T26's from 172 to 22,
and a transition from 76 to about 30 microseconds. The proof search is in: depth-first over decision edges, OR at the
perspective's decisions and AND at everyone else's, a table of proven
and refuted keys, and a path bound for loops; under a turn objective the
recipient search runs it first and plays a first decision that opens a
proven line in every world. Its third pass made the hard puzzles prove in
seconds on the bench. The edges out of a position come in the order the
actor would try them, by a reading of the board that is never a value:
a terminal first, then the other players' life, the actor's floating
mana, untapped lands and hand, the creatures on each side with their
power and abilities, and an announcement read by the board once the
whole stack has resolved, since until then it shows nothing of it. A
position met again on the line is refuted at once, whoever came back
made no progress, and a value that came from such a loop is not
remembered below the position it returned to. A reply that refuted one
position is tried first at its siblings. The key now reads only the
snapshots the live state can reach and names an ability instance by the
object it was, so resolved abilities in either order key the same; the
bench's `key-count`, `key-orders`, `key-diff`, `walk` and
`prove-children` modes found both. The harness searches every
enumerated decision rather than the first sixty-four, and a bench root
certifies its payment classes as the recipient's roots do, without which
T26 enumerates 256 edges instead of 194. On the bench: T25 3,348 nodes
in 1.7 seconds (was 9,558 and 5.7), T21 3,254 in 4.2 (was unproven),
T26 4,248 in 5.3 (was unproven in 400,000). Through the harness, one world, twenty thousand nodes, the
recipient search now solves T21 in 17 seconds (was 96), T25 in 4.5 (was
16) and T26 in 16 (was not solved), and the quick sweep's nineteen in
four seconds; the game-core kernel's portable limits let a search see
every enumerated decision, where 128 stopped every puzzle at its first
one. T23's mana loop
is found by the search itself. A mana loop witness is the rules key of
the board once everything pending has resolved, with the perspective's
pool left out, and that pool by kind; when a line of the perspective's
own decisions reaches a position whose settled board an earlier position
on the line settled to with less mana, the loop can be repeated for any
amount of the kinds that grew, so the search goes on under that
assumption: a payment takes those kinds as given, a variable they pay
ranges over what the board could use (every player's life and every
creature's toughness, plus a margin), the assumed pool leaves the key so
the loop comes back to one position, and the loop's own announcements
are not offered again, the assumption being what they were for. The
assumption lives on the engine, never in the state or on the wire, and
the harness plays the proven line one decision at a time: the loop runs
for real until the real pool suffices, and the concrete win is what is
finally proven. What a loop produces depends on nothing the pool could
forbid, and its steps are the perspective's alone, so the assumption
claims no more than the loop delivers; the one gap is mana burn, which
the assumed line never pays and the real line may, by less than one
loop's worth. The steps of a loop found once are tried first wherever
they are offered, never the step just taken again on top of itself. The
recipient kernel keeps a proof table from one decision to the next,
keyed by the rules state without the hypothesis's handles or its random
generator, with the loop steps found; a decision played from a proven
line leaves the rest proven, and the first decision of a root the table
already holds is the first whose position it holds proven too. On the
bench T23 proves in 360 nodes and one second, where 400,000 nodes found
nothing, and through the harness the four hard puzzles now solve in
4.0 (T21), 10.1 (T23, over 46 decisions), 2.0 (T25) and 6.3 (T26)
seconds; the full sweep solves 22 of 24, T17 and T22 failing in graph
export. Not yet done from this step: retiring the planning machinery, and the cast commit, prompt
projection and engine clone that dominate a node, now about 30
milliseconds on T26 and 1.4 on T21.

### 5. Budgets and deadlines

Bound search by nodes and decision depth; drop the rules-work budget from
the request or keep it only as a transition guard. Measure the WASM replay
of captured searches at the policy above and record p50, p95 and max
against the 1,500 ms host deadline. Then continue the transition plan:
the TypeScript host and worker for the recipient ABI, face-down cards and
teams, and decklist priors for unknown opponents.

**Status, 12 September 2026.** Search limits carry an optional wall-clock
deadline, a clock function and an end time, checked at every node entry of
the minimax and proof searches; a passed deadline interrupts the search at
once and the best line found so far stands. Natively the clock is the
process's own; the dedicated recipient artifact imports the host's
(`vizier_host.now_ms`) and its search export takes the budget in
milliseconds (recipient ABI 2). Two head-to-head games against V8 at one
world, depth 4 and 2,000 nodes ran to completion, 34 turns each, one win
apiece, with recipient decisions at p50 17 ms, p95 197 ms and a maximum of
5.6 s; the deadline bounds that maximum. The TypeScript host and worker
exist: the game core exports the seat's checkpoint and binds each step of
a decision (`recipient_host.rs`), and the browser-local game worker runs
the `adventure-v5` opponent from the bundle's `local/recipient-search.wasm`
under a 1,500 ms deadline, as the
[recipient envelope design](recipient-checkpoint-envelopes.md) records;
its Node duels against the V2 policy complete but lose by decking at
turn 66, so play quality under the browser budget is the next
measurement. Opening hands are not searched yet: no world can be built
from a recipient checkpoint at a pre-keep position, and the host keeps.
Face-down cards, teams and priors for unknown opponents remain.

### 6. Evaluation

The leaves of a belief search are priced by `MaterialEvaluator`. Until 12
September 2026 it read the visible sizes alone, a life point at 12 and a
2/2 at 250, so a trade of a 2/2 for a 2/1 looked six points worse than
taking the damage and the browser opponent bled out without blocking. The
duel harness (`web/tests/adventure-bot-worker.test.ts` against the V2
policy, five games a seat, the search opponent on the white or the green
vanilla deck) went from 2 wins in 10 to 5 in 9 on repricing life alone: a
point is 40, and the last ten points cost 12 more per point squared, so a
chump block or a race is right when the alternative is dying.

The pass that follows takes the shape of Forge's `CreatureEvaluator` and
phase's `eval.rs`, but reads characteristics instead of naming printed
keywords. A search world reports every permanent through its current
characteristics (`observe_for_evaluation`): a creature's present power
and toughness, so an Aura or an anthem counts; for each creature, how
many of the opposing creatures may block it under the evasion those
characteristics express, flying against flying or reach, fear against
black or artifact creatures, and a landwalk against a defender who
controls no land of its type, computed from one derivation per permanent;
and the keywords whose value is not about being blocked. The engine's own
block legality (`can_block_attacker`, which also knows walls, protection
and every static restriction) is the reference for that count and gave
the same answers on the vanilla decks, but it derives characteristics
inside each of its checks and costs twelve microseconds a pair, which at
every leaf raised the p95 search from 71 ms to 1.6 s and interrupted 194
of 2,271 decisions; making it derive once per object and answer a whole
board is the way to put it back. A creature is
60 + 45 power + 30 toughness, plus 30 power times the share of the
opposing creatures that cannot block it, plus 30 + 15 power for first
strike, 15 per point of trample beyond the first, 210 for indestructible
and 30 for banding, less 27 power + 120 for defender and 10 while tapped;
a land is as before; any other permanent is 40 + 30 per point of mana
value, the proxy that stands in until its effect is priced. Evasion is
therefore a fact of this board rather than of the card: a flyer facing no
flyer or reach is fully evasive, and the same flyer facing a reach
creature is not. The report costs one characteristics derivation per
permanent and one legality check per creature pair at each leaf.

Two more rules came from watching the bot play. A creature is priced by
the characteristics it keeps past this turn (`derive_settled`: the
current derivation without the effects that end with the turn, its
combat or a step of it), because a pump has done all it will by the time
a horizon is quiet; the rules still see the 5/5 for combat inside the
horizon, so Giant Growth is played when it changes a block and never for
the points it would show at a leaf. And among root candidates the
horizon cannot tell apart, the one whose own step leaves the actor best
off now is played: a mana ability's mana is gone by any quiet leaf, so
tapping a land for nothing scored exactly as passing and won the tie by
its place in the order, the mana-first order the proof search wants.
A planning step, a cast or a mana ability, goes behind a committed one at
equal scores, and a committed step is read by the static value of the
position it leaves, so an attack that gains nothing within the horizon
loses to not attacking, and a land drop wins. The tie was only half of
it: a bare activation also scored two points better than passing in the
opponent's draw step, because it reset the passing, so the opponent had
to pass once more inside the horizon and its land drop in the main phase
fell outside it. A horizon that counts decisions rewards any step that
makes the opponent spend one on nothing, and the activation itself was
such a step. Depth now counts progress: a pass that only hands priority
over, in the same step with the same stack, costs no horizon
(`SimulationHorizonCost::PriorityHandoff`), nor does a mana ability
activated on its own with the move kept, and what follows is read at the
depth they were; a pass that ends a step or resolves a stack object
costs one, as does a forced reply that does, and so does every
announcement. The ensemble path treats a hand-off like a committed step
for the other player rather than joint planning, and worlds that
disagree only on whether the reply was forced take the higher cost. The
puzzles felt this at once, since a puzzle line is mostly announcements
and the passes that resolve them: at one world, depth 8 and 20,000 nodes
against the passive opponent, T16 went from 15.6 seconds to 0.2, T20 from
2.5 to 0.2, T21 from 95.8 to 6.5, T25 from 15.8 to 3.0, and T26, unsolved
at 102 seconds, solved in 9.0. The gate's sweep on the same settings
solves 22 of 24 in 10 seconds of wall clock over eight jobs, T23
included at 8.8 seconds, where it had run out of decisions after 3,923;
T17 and T22 still fail in graph export before any search. Both have since
been fixed and **the sweep solves 24 of 24**. T17's root sampler reconciled
Fork's copy of a Fireball against the decklist and found the deck's only
Fireball already spent. T22's graph refused to export an ordered selection
that was not a declared target, to the player who had made it; the
[recipient boundary](bot-state-coverage.md#native-source-and-target-reference-component)
now scopes that selection to its announcer instead of refusing it outright. An Aura is
worth nothing
of its own, since what it does shows in the creature it is on, which
stops Firebreathing being cast on the opponent's creature for the
permanent count. With all of this, five games a seat against the V2
policy came out 3 wins in 5 on white and 1 in 5 on green. One green game
reached the 66-turn limit as a standoff, and the batch before it had
four: a dozen 6/4s and 3/5s facing eighteen 2/2s and 2/1s at 16 life
against 8, neither side finding an attack the other cannot block down,
the V2 driver never attacking into a bigger board and the search seeing
no profit in attacking into three blockers a creature. The other green
losses were races: a 3/5 attacking for three a turn into two and three
small attackers that swing back for four, when holding it as a blocker
that kills any of them would have won the board. Both ask for what a
depth-4 horizon cannot see, several turns of attacks, and are open:
an evaluation of what a board's attackers cost its defender over the
turns to come, or a longer horizon on the boards where combat decides.

The standoff had a mechanism, read on a native copy of the board: twelve
6/4s and 3/5s against ten 2/1s and eight 2/2s. A decision node enumerated
its edges by forking the engine once per legal action, and a declaration
offers thousands of subsets, so a combat node cost about 10 ms and the
browser's budget ended at depth 1 with every attack but "none" dropped
as interrupted. Three things changed. A declaration or a pass is an edge
whose position waits until the search takes it, since it answers what
the rules ask in one step (`SimulationDecisionEdge::position` is then
`None`, and `reached` forks it on demand); only announcements fork at
enumeration, because their completions are found by taking them.
Permanents the rules cannot tell apart, the same card, characteristics,
status, counters, designations and applicable effects with nothing
attached, form a class (`Context::classes`), and a declaration names the
first members of a class rather than each: the twelve attackers become
seven-by-seven counts, forty-nine declarations instead of four thousand,
none and all first and then by size descending. A block declaration is
read as a pattern per attacker, how many of each blocker class block it,
with attackers of one class carrying patterns in a fixed order, and its
prefix goes none, a maximal spread, then by blockers used ascending and
by the most on one attacker ascending, the biggest attackers first, so
the single and small multiple blocks a defender chooses among come
first and the spread stands for blocking everything; a first draft went
by blockers used descending, and a batch of twenty games a seat showed
the bot chump-blocking its way to losses in ten turns on green. And
at the first horizon a root action may spend up to a quarter of the
remaining budget rather than an equal share of it, since the actions
come in the order the actor would try them. A node on that board fell
from 10 ms to about 2 ms natively, and a 20,000-node search that stopped
at depth 2 completes depth 4 in 3,451 nodes and takes the game into
combat. The exact reply set at a declaration is still the cost: a
small board of two Wurms and a Treefolk against two Lions and two
Unicorns has 257 distinct block replies to the all-out attack, each with
its damage steps, so the first horizon of the declaration takes about
9,300 nodes over its six candidates. The browser deadline is 3 s and
4,000 nodes for that reason; quiet decisions never come near it. Twenty
games a seat on the gate host then came out 9 in 20 on white and 14 in
20 on green, no game past 28 turns where the batch before had seven
standoffs at the 66-turn limit, and 11 of 8,593 decisions interrupted
against 1,402.

The block oracle the engine uses for one pair (`can_block_attacker`) now
answers through `BlockOracle`, which remembers each object's facts,
keywords, static restrictions, wall status, the land types a defender
controls, across every pair it is asked about, so the previews and the
forced-block checks pay one derivation per object; a fresh context on
the wide board fell from 1.07 ms to 0.59 ms with that and with the
classes computed only where a declaration is offered. The evaluator
keeps its characteristics core: through the oracle a leaf cost 2.0 ms
against 0.05, because two of the oracle's checks, protection and the
labeled defender partition, are still per pair, and the core agrees with
the oracle on these boards (the wide-board test reads both). Making
those two per object as well is what would let the leaves use the
engine's legality.

The standing measurement is the hosted service's `bot-remote-duels.sh LABEL
GAMES`: a snapshot plays GAMES games a seat on the gate host through the real
game and search worker modules against the V2 policy, eight at a time
(`bot-duels.sh` locally), and `bot-duels-summary.py` reports wins, turns, decision timing,
interruptions and completed depths a seat. Twenty games a seat take about
twelve minutes there; five a seat here were noise, 3 in 5 and 1 in 5
being consistent with one strength. Timing under eight parallel games is
pessimistic by the host's contention and is read for shape, not for the
deadline.

What is still missing, in the order it matters: activated and triggered
abilities (a pump or a ping is invisible until it resolves inside the
horizon), regeneration, protection as a defensive value, card quality in
hand, tempo (an untapped mana source with a use), and weights fitted from
play rather than chosen; phase fits its feature weights from 17Lands
replays, and the harness here can fit them from self-play once the
opponent completes games under the browser budget.

## What this changes in the existing plans

The state side of [recipient engine transition](recipient-engine-transition.md)
is unchanged. Its Phase 5 strength and portable gates now run on this
search. The [minimax record](bot-minimax.md) and
[performance record](bot-search-performance.md) remain the V8 history;
their reversible-planning, policy and root-reservation sections describe
machinery this plan retires rather than extends. Browser integration
shipped on this search as `adventure-v5`; the
V8 browser design, kept by the hosted service, stays as the record of the
simulation path.
