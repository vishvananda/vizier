# Engine state representation for search

Status: implemented

The node pass of September 12 (recorded in [the search agent
plan](bot-search-agent.md#2-make-a-transition-cheap)) took the wide board
from 1,230 to 850 microseconds a node and left a profile in which the
remaining cost is the state's representation rather than any one hot
function: every transaction forgets everything derived from the state, every
fork drops the state's indexes, the transposition key labels the state from
nothing at every node, and a fork copies the whole state. This records the
changes to that representation, the order to make them in, and the loop each
one is validated in. The loop is the point: each step lands with a test that
runs in seconds and a bench number, and the gate chain, the puzzle sweep and
the duels run once, at the end.

## Where a node's time goes

Measured on September 12 with the profiling build of `search_node_bench`
(`--features compiler,runtime-profiling`) on the `wide` board, the vanilla
standoff: 42 permanents at an attack declaration, 850 microseconds a node.

| Part of a node | Share | What it does today |
| --- | ---: | --- |
| Search projection | 30% | Two thirds is fresh derivations after the transition renewed the memo; the rest is the warm walk of 42 permanents, four times over, and the attack and block previews |
| Transition | 24% | The state-based pass derives every permanent again; staging one `PriorityChanged` event costs 45 microseconds |
| Transposition key | 17% | Four walks of the state to label its entities, two signing rounds, four sorts, then the key walk |
| Fork | 4% | A deep clone of the engine |
| Bindings | 4% | |

The counters behind the first two rows, on the wide board: one pass
transition performs 42 characteristic derivations, 42 effect orderings and
42 static-source queries, and renews the memo three times; one fresh
projection after it performs 42 derivations and 42 controller derivations
over 84 memo lookups. A memo hit costs 96 nanoseconds and a derivation about
two microseconds, so those 126 derivations are about a third of the node,
and none of them can have changed: a pass changes priority and nothing else.

## What the representation does that costs this

Each item names the code as it stands, since each step below changes it.

**Derived facts are keyed by an epoch that every mutation renews.** The memo
(`state/characteristics/memo.rs`) keeps characteristics, controllers,
pre-layer-7 values and payable ranges per state under a `MemoEpoch`, in a
thread-local table of the 256 most recent epochs. A clone shares its
parent's epoch, so a fork reads what its parent derived; but
`EventTransaction::new`, every `stage`, `commit` and undo
(`state/event_journal.rs`), and every write accessor
(`state/game_entity_access.rs`) renew the epoch, so the first event of a
transition forgets everything, whatever the event was.

**Index caches do not survive a fork.** `GameIndexes`
(`state/game_indexes.rs`) holds four caches inside each game's runtime:
the characteristic effect index, the conditional-duration index, the
proposal index and the static-contribution source index. Each is a
`RefCell<Option<Index>>` whose `Clone` returns `Self::default()`, so a fork
rebuilds all four on first use: a scan of every effect for the first, of
every object for the last. Their invalidation is already event-driven and
per game (`state/event_index_invalidation.rs`: zone, effect, relation,
object-creation and face or copy events), with `Rollback` on undo, and
`validate_characteristic_effect_index` and
`validate_static_contribution_source_index` compare a cache with a full
rebuild. The cells are also why `MagicState` is not `Sync`, which is why the
engine's shared initial state sits behind a lock.

**A fork is a deep copy.** `HypotheticalPosition::fork` is `self.clone()`.
The card pack is a handful of `Arc`s; the state is not: `MagicState`
(`state/topology.rs`) clones the participants, the game instances with their
object, effect and relation stores (`Vec` of entries plus an order `Vec`
each), the component and owner-binding arenas, three entity directories,
the last-known store, the record schemas and directory, the scheduler and
the RNG. Each `ObjectState` clone allocates for its substrate's component
list (`CardSubstrate::Components { components: Vec<_>, .. }`, one entry for
an ordinary card), and for any counters (`BTreeMap`), designations (`Vec`),
deathtouch sources (`Vec`) or copy state (`Box`) it carries.

**The key labels the state from nothing.** `Labels::build`
(`state/hash_key.rs`) walks the state to collect every timestamp and
sequence, ranks them, walks it again for referrers, signs every component,
object, effect, relation and reachable snapshot in two refinement rounds,
sorts each kind by signature, and only then walks the state once more for
the key itself. Nothing of the previous node's labels is kept, though a
transition changes a few entities and adds a few timestamps.

**Staging an event does per-event work over the whole state.** For each
event, `stage_boundary_events` (`game/command.rs`) computes phasing markers,
checks that the event's proposal families are resolved, stages it (apply,
index invalidation, memo renewal), runs the damage, tap and land-play
observers and the damage markers; the transaction then retains intervening
triggers, collects mana-activation triggers, runs the state-based slice and
completes. The 45 microseconds for a priority change is the total; the split
inside it is not yet measured.

**The search reads a full view to enumerate decisions.** Decision
enumeration materializes a `MagicView` through `project_for_search` at every
node: 42 permanents with their tap state, mana abilities and the attack and
block previews, about 80 microseconds warm. The plan already lists the
enumerator over engine state as a later cut; it stays last here.

## The loop

The rule from [the iteration-speed record](bot-iteration-speed.md) stands:
every check between two edits finishes within two minutes, and most within
ten seconds. Nothing end to end runs until the pass is finished.

After each edit, in this order:

1. The step's test module: `cargo test -p vizier-magic --lib <module>` with
   `scripts/bot-dev-env.sh` sourced. A warm incremental library rebuild is
   about nine seconds and the test binary eleven; the tests themselves are
   under a second each. The module is the one the step names below.
2. The verified bench: the profiling build of `search_node_bench`, run as
   `VIZIER_VERIFY_MEMOS=1 target/release/search_node_bench wide 2000`, so
   cached answers on the search path are checked against fresh derivations.
   Each characteristic answer is checked once per mutation epoch. A stale
   entry panics with the memo's name.
3. The number: `search_node_bench wide 6000` without verification, reading
   `cpu_us_per_node` (thread CPU time, not wall time; the machine is often
   loaded) and the span table beneath it. Copy each step's binary to
   `$CLAUDE_JOB_DIR/tmp/bench_<step>` and run the previous step's binary
   beside it, interleaved, so load hits both alike. Then T25 and T26 once
   the wide number holds, since they carry effects, auras and counters.
4. After a batch of edits, not after each: `cargo clippy -p vizier-magic --lib
   --features compiler -- -D warnings` (a minute) and `cargo fmt`.
5. Commit the step on the branch when its tests pass and the bench moved.
   Its counters are its assertions from then on.

Not in the loop: the workspace clippy on every target, the three library
suites, the structure and architecture checks, the puzzle sweep, the duels,
the browser suite, staging and deploy. They run once, in the closing
section below.

### The fast tests

Five kinds of test cover every step; each runs in well under a second on a
board of the bench's size.

**Counter tests.** `profile::begin_transition_counts()` and
`finish_transition_counts()` (`state/profile.rs`, compiled under `test`)
bracket one transition or one projection on a fixture board, and the test
asserts exact counts: derivations, controller derivations, memo lookups and
renewals, index builds, static-source queries, objects scanned. The L200
workload (`performance/l200.rs`) already asserts its counters this way. Each
step turns the number it cut into an assertion, so a regression is a failing
one-second test, not a slower sweep found a week later.

**Verified explores.** `MemoVerification::enter()` around an explore from a
fixture board, through forks and transitions of every kind the step
touches: pass, cast, resolve, attack, block, damage, tap, counters, an
effect created and expired, a zone change, an abort. Every memo hit is
compared with a fresh derivation. The existing
`memos_agree_with_fresh_derivations_across_forks`
(`game/analysis/simulation_key_tests.rs`) is the pattern. Explores are
bounded, since the wide board offers thousands of attack declarations: the
first sixteen children at each level, plus scripted lines as the bench's
`walk` mode follows them. For step 2 the memo module also gains, under
`test`, a check that re-derives every remembered entry of a state and
compares, which catches an entry that is stale but never read.

**Index reference checks.** `validate_characteristic_effect_index` and
`validate_static_contribution_source_index` after a fork and a mutation in
the child, on both the child and the parent, beside the eleven existing
tests in `state/game_index_isolation_tests.rs` and
`state/game_index_invalidation_tests.rs`.

**Key agreement.** The incremental labels of step 3 must equal
`Labels::build` from scratch on every position of an explore; on a
difference the test prints both `rules_key_trace` outputs. The existing
bisimilarity tests (`positions_with_one_key_offer_the_same_continuations`,
`identical_permanents_are_interchangeable`) hold whatever the labels do,
since labels only choose the order the exact key walks the state in.

**Sharing checks.** For step 5, `Arc::ptr_eq` on each shared section after a
fork, and after a mutation in the child the parent's pointer is still the
pre-fork one.

### Fixtures

The bench's boards (`t21`, `t23`, `t25`, `t26`, `wide`) move from the bench
binary into a module the library's tests can also build from, under
`#[cfg(any(test, feature = "compiler"))]`, built through `MagicEngine::new_puzzle`
from `fixtures/cards/supported-playtest.jsonl` as `simulation_key_tests.rs`
builds its puzzles. One board is added: `lord`, the wide board with a
Crusade on the white side, so that every derivation consults a static
source. It is the worst case for step 2 and the case step 6 improves. The
pack also holds Goblin King, Bad Moon, Holy Strength and Giant Growth for
the effect and aura cases the verified explores need.

## The steps

Ordered by cost removed against exactness risk and size. Estimates of the
cut are from the span shares above and are replaced by measurements as each
step lands.

### 1. Indexes survive a fork

Each cache becomes `RefCell<Option<Arc<Index>>>`; `Clone` copies the `Arc`.
Invalidation is unchanged and replaces only the child's `Arc`; a child
cannot reach the parent's cell. The index content is what it was, so the
reference checks decide the step.

Tests: the eleven existing index tests; a counter test that forks a warm
wide position and projects in the child with zero index builds; a test that
casts in the child, sees the child rebuild, and finds the parent's
`validate_*` true with no rebuild on its next query.

Expected: tens of microseconds per fork. Small, safe, and it makes the
counts of step 2 clean.

### 2. Derived facts survive a transition

The epoch stays, so forks remain isolated, but a renewal carries forward
what the change could not have touched. Three parts.

**The journal says what changed.** `EventTransaction::stage` reads the epoch
on entry, stages the event as now (the accessors inside `apply_event_kind`
renew the epoch as they do today), and then renews once more, inheriting
from the entry epoch filtered by the event's kind. The intermediate epochs
are abandoned. This is sound because the event is the mutation:
`apply_event_kind` is the one application function and the checked
transaction mode rescans the whole state after it. The kinds classify as:

- objects, for the events that write one object's record: counters,
  designations, permanent state, damage, knowledge, component owner, and
  the capture of a last-known snapshot (which writes no object at all);
- everything, for the events that can change what affects any object:
  zone changes and draws, object creation, face and copy changes, effect
  and relation events, undo, and any kind not listed;
- cursor, in the second part, for the events that write only flow cursors
  and priority.

`EventTransaction::new` stops renewing, since nothing has changed yet;
`commit` inherits as a cursor change; undo, the query-state swaps in
`game/transaction_query.rs` and every direct write accessor keep renewing
with nothing inherited, as today.

**Each entry declares what it read.** A derivation is isolated when it read
only its own object: no effect parts from the index, no static source
consulted, no characteristic-defining ability, no control-changing
candidate. `derive_fresh_kept` learns this from the paths it took (the
query carries a flag those paths set) and the memo stores it beside the
entry. On the wide board every derivation is isolated; on the lord board
none is. An isolated entry survives an objects change unless its own object
is named; a board-dependent entry survives only a cursor change. The other
memos verification covers (payable ranges, mana units, pools, payable
abilities, static cost sources, spend permissions, structural abilities)
are board-dependent throughout this step.

**Inheritance is lazy.** The new epoch's memo records its parent epoch and
the filter; a miss walks to the parent through the filter and copies a hit
up. A stage costs nothing beyond the record, a fork's children all inherit
from the parent's epoch, and an evicted parent is simply a miss. Nothing is
ever moved out of a live epoch.

A third part, once the first two hold: an effect event invalidates only the
objects the characteristic effect index lists as its candidates, and
everything when the affected set is dynamic; then a resolved Giant Growth
re-derives one creature, not forty-two.

Tests, in a new `state/characteristics/memo_tests.rs` and a
`game/analysis/node_cost_tests.rs`: the wide pass transition performs zero
derivations and zero controller derivations while still renewing; the lord
pass re-derives everything (until the cursor part lands, then zero); a
counter on one creature re-derives that creature only; casting Giant Growth
re-derives everything (then one, after the third part); the verified
explores on `wide`, `lord`, `t25` and `t26` with the mutation gallery above;
the cross-fork test (parent warm, child adds a counter, parent's entry
unchanged and verified fresh, a sibling forked afterwards inherits the
parent's); the abort test (an aborted transaction inherits nothing); and
the re-derive-everything check after each event kind.

Expected on wide: the 126 derivations a node become zero, about 250
microseconds of the 850.

### 3. Key labels from the previous node

Two cuts. First the cheap one: the collect and referrer walks read the same
fields and become one walk, and component signatures, which change only
with a component's current object or its designations, are kept between
the zone and designation events that change them. Then the incremental
one: the position keeps its `Labels` (collected sets, ranks, both rounds of
signatures, the orders), and after a transition the journal's change
classification from step 2 names the entities to recompute. Ranks of the
sets that only grew are unchanged for their old members and appended for
new ones; a set that shrank is re-ranked from its sorted vector. Round-one
signatures are recomputed for changed entities, round-two for those and for
every entity whose referrer features include one of them, and the orders
are re-sorted from the signature tables.

Exactness: labels choose the order in which the exact key walks the state.
Wrong labels can only under-merge two positions that should share a key;
they cannot merge two that differ, because the key hashes every entity's
content. The key-agreement test therefore decides the step: incremental
labels equal from-scratch labels at every explored position, on all five
boards, through every event kind.

Expected: most of the 17%, about 100 microseconds.

### 4. Stage an event without a whole-state pass

First spans inside `stage_boundary_events` (proposal check, apply,
observers, markers) and around the trigger collection, on the bench, since
the 45 microseconds is a total. Then the cuts the spans point at, expected
to be: observers that scan the battlefield for an event kind they cannot
match return by kind first; the proposal-family check answers from the
proposal index by event kind instead of walking effects; the trigger
retention and mana-activation collection return early when the transaction
staged no event of a kind any trigger observes. The memo renewal per stage is
already cheap after step 2.

Tests: counter tests that a pass transition on wide scans zero objects and
zero effects outside the state-based pass, with a counter added where the
spans found the scan; the existing trigger and replacement tests
(`state/event_trigger_tests.rs`, the game's replacement modules) unchanged.

Expected: 45 to about 10 microseconds per priority event; the transition's
share from 24% to about 12%.

### 5. A fork that copies what changes

First a measurement: allocations per fork on the wide board, through the
`allocation-profiling` feature's window in the harness. Then, as measured:
the cold sections behind `Arc` with `Arc::make_mut` on write (the component
and owner-binding arenas, the record schemas, the last-known store, the
header), a substrate for an ordinary card that names its one component
without a `Vec`, and empty counters, designations and damage sources that
cost no allocation to clone. `PartialEq`, the encoding and the record types
are unchanged, so the existing round-trip tests decide the step with the
sharing checks and the allocation count.

Expected: the fork from about 34 to about 15 microseconds; small now, but
its share doubles once steps 2 to 4 land.

### 6. Cheaper derivations where they still happen

After step 2, derivations happen for changed objects, after effect events,
and for every object on a board with a static source. Two cuts, each after
its own measurement on the lord board and T26: printed characteristics per
definition and face kept in the pack, so `base_characteristics` clones one
value instead of building type line, abilities, keywords and substitutions
from the catalog per derivation; and the static-source consultation reading
the source's pre-layer-7 values and controller from the memo, which the
`before_power_toughness` and `controllers` maps already hold, so a
board-dependent derivation costs one selector match per source and nothing
else.

Tests: counter tests on the lord board (derivations per pass, static-source
candidate visits), the verified explores.

### 7. Enumerate decisions from the state

The enumerator over engine state with a handle table, replacing the
`MagicView` a node materializes. The largest refactor and the last step,
taken only if the target below is not met by the steps before it.

## Results, September 13

Each step landed as its own commit on `codex/bot-public-analysis`, with
its tests, and was measured on the profiling bench by thread CPU time,
interleaved with the previous step's binary on the same board. The machine
carried a load average between 5 and 50 during the day, so each pair is
comparable only with itself; the counters are exact.

| Step | Wide, CPU microseconds a node, before and after | What the counters say |
| --- | --- | --- |
| 1. Indexes survive a fork | 783 and 783 | A child of a warm position projects and transitions with zero index builds |
| 2. Derived facts survive a transition | 1,096 to 999 and 1,077 to 961 at a load of 20; with the cursor class, `lord` 1,532 to 1,289 and T26 4,178 to 3,539 | A pass transition derives 0 where it derived 42; the projection after it derives 0 where it derived 84; a pass under a Crusade derives 0 |
| 3. Key from one buffer, ranks by search | 933 to 862 and 819 to 759 | The key walk from 74 to 44 microseconds, the key from 196 to 151 |
| 4. No state-based check after cursor-only events | 739 and 767, 770 and 743: noise on this board | The state-based derive runs 1.15 times a node where it ran once per transition |
| 5. Shared sections, no batch copy, the actor from the flow | 651 to 506 and 650 to 534; T26 1,957 to 1,718 | A fork from 228 allocations to 17 and from 33 to 8 microseconds; projections per node from 1.21 to 0.97 |
| 6. Payment answers across cursor changes | 592 and 590 on wide; `lord` 817 to 769; T26 2,461 to 2,357 | The static-restriction scan from 42 to 11 microseconds a node, the structural mana scan from 34 to 24 |

Against the tree before the pass, in one session at a load of 10 to 25:
wide 1,360 to 827 and 1,365 to 1,043; T25 1,263 to 942 and 1,181 to
1,097; T26 5,581 to 3,847 and 3,345 to 2,410. The best unloaded figure
for wide was 506 microseconds a node, against 783 for step 1's binary at
the same load early in the day: about a third off, short of the 450 the
targets asked for.

What a wide node costs now, by span at a load of 17: the projection 244
(the action offers 122, of which the mana offers 93; the rest of the view
65; the previews 42), the transposition key 208 (the walk 44, the signing
41, the orders 22, the collect walk 18, the ranks 16), the transition 200
(staging 37, the state-based pass 28, completion 20), the action context's
bindings 40, the fork 20, the evaluation 45.

Step 2 differed from the plan in one respect: an object's own record
changing drops every board-dependent entry, and the third part (effect
events dropping their candidates alone) landed together with relation
events dropping their endpoints and zone changes dropping the objects
that move, unless a static source leaves or anything enters the
battlefield, which only the pack could tell is a source. Step 6 differed
in what it cut: the derivations that remain after step 2 were too few to
matter, and the payment memo's answers, asked by every projection, were
not, so they inherit across cursor changes as characteristics do; a mana
unit and a pool record the event that produced them and stay
epoch-exact, which the verification guard found in seconds. Step 7 was
not taken.

The remaining cuts, in the order they would pay: labels for the key from
the previous node's labels, as section 3 describes, which is a third of a
node; the mana offers, which every projection recomputes from the
player's permanents and could inherit under the same classes; the action
context's canonical handle order; and the enumerator over engine state
in place of the view.

## The end

Once, after the last step: `scripts/bot-remote-gates.sh --sweep` with the
puzzle file and card pack on the gate host, which runs formatting, the
workspace clippy, the architecture and structure checks, the three suites,
the test selection and the full sweep; then a standing duel batch with
`scripts/bot-remote-duels.sh`; then the numbers and the sweep result go
into the search agent plan's section 2 beside the September 12 paragraph.
Then stop: the push to `origin/main` and the adventure bundle restage and
deploy wait for the go-ahead, with the CPU figures, the commit list and the
exact commands in the report. The pass ended this way on September 13; the
gate and sweep results are in the search agent plan.

## What this changes in the existing plans

The search agent plan's "next cuts" at the end of its section 2 (keep
derived characteristics across a transition, stage an event without a full
index pass, label the key from the previous node's labels) are steps 2, 4
and 3 here. The iteration-speed record's loop gains the counter tests and
the shared boards module, and `scripts/bot-check.sh` adds the two new test
modules to its default set. The 1,500-line file limit already presses on
`state/characteristics.rs` (1,411 lines) and `state/hash_key.rs` (1,357):
the memo inheritance and the incremental labels go in submodules.
