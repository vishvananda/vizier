# Live engine performance

Status: active

## Search cache misses and stalls

On the Xeon E5-2696 v4, Vizier executes fewer instructions per matched
game but spends more cycles fetching code and waiting for data. The
largest measured difference is instruction delivery. At 60 cards the
gap is 7.28 million cycles per game, and the difference in instruction
fetch stall counts alone is 4.16 million cycles. These counters overlap.
Their differences measure the size of the symptoms. Adding them or
subtracting them from runtime would overstate the potential savings.

### Hardware counters

The [Linux counter procedure](../tools/engine-comparison/README.md#search-hardware-counters-on-linux)
used engine `73efc1f320` and Cantrip `bf480c7c269f` in the same executable.
Rust 1.98.0 used Cantrip's native release profile with optimization level
3, line tables and 16 codegen units. The builds used the system allocator,
no additional compiler flags, no profile feedback and no post-link changes.
These results cover the nine-turn Bolt/Bears scenario. The libraries change
size while the actions and the small battlefield stay the same.

Each counter group ran in three alternating process pairs per deck size.
Each process measured 3 rounds of 16 games after warmup, counting one
engine's game loops. The two CPUs were 87 for 60 cards and 32 for 240.
All groups ran without multiplexing. The table gives median counts per
game, with millions marked M. Cycles and instructions were present in all
nine groups. Ratios use each engine's medians. The host was shared.

| Measure | Search 60 | Cantrip 60 | Search 240 | Cantrip 240 |
| --- | ---: | ---: | ---: | ---: |
| Core cycles | 25.32 M | 18.04 M | 25.11 M | 20.35 M |
| Retired instructions | 18.47 M | 26.29 M | 19.60 M | 30.99 M |
| Instructions per cycle | 0.73 | 1.46 | 0.78 | 1.52 |
| Cycles with no micro-ops delivered to a ready back end | 14.77 M | 5.75 M | 13.36 M | 6.03 M |
| Instruction-cache misses | 738,000 | 386,000 | 686,000 | 394,000 |
| Fetch stall cycles | 8.16 M | 4.00 M | 7.06 M | 3.59 M |
| L2 code read misses | 863,000 | 306,000 | 868,000 | 330,000 |
| Instruction address translation walks | 9,581 | 977 | 9,847 | 2,544 |
| Micro-ops from the decoded instruction cache | 3.43 M | 9.67 M | 4.06 M | 13.35 M |
| Branch mispredictions | 117,664 | 51,780 | 137,281 | 63,903 |
| Mispredictions per branch | 3.86% | 1.04% | 4.18% | 1.05% |
| Recovery cycles | 0.67 M | 0.29 M | 0.78 M | 0.37 M |
| Stall cycles with a pending load | 6.19 M | 3.44 M | 5.95 M | 3.72 M |
| Stall cycles with a pending L2 miss | 3.06 M | 1.26 M | 2.86 M | 1.50 M |
| Retired loads missing L2 | 64,998 | 39,084 | 75,873 | 67,721 |
| Retired loads missing L3 | 987 | 587 | 2,609 | 2,049 |

When the execution units could accept work, Vizier went through many
more cycles with no micro-ops arriving. This includes more than cache
misses. The row uses `idq_uops_not_delivered.cycles_0_uops_deliv.core`.
The narrower fetch stall count uses `icache.ifdata_stall`.
Fetch stalls ran 2.01–2.07 times Cantrip in the three 60-card pairs
and 1.87–1.98 times at 240. Both engines delivered about 17 million
micro-ops through the legacy decoders. Cantrip reused many more decoded
instructions. Vizier also mispredicted more branches despite executing
fewer of them. Recovery includes other machine clears, so it gives only
a rough indication of the cost of branch misses.

At 60 cards Vizier had fewer retired loads missing L1 data cache
(111,380 versus 150,024), but substantially more of its loads missed L2.
Only about 1.5% of either engine's retired L2 load misses also missed L3.
This points to locality within the cache hierarchy. The larger deck adds
cost to Cantrip while the Vizier code footprint remains expensive in both
games. The shrinking relative gap at 240 cards is sensitive to that
workload difference.

### Where the stalls occur

In separate 60-card runs, the smallest set covering 90% of cycle samples
spanned 620 code pages and 857 symbols for Vizier, versus 196 pages and
192 symbols for Cantrip. Pages and symbols are ranked independently.
Each page represents a sampled 4 KiB address range. This measure counts
code locations and says little about total resident memory.
The top 20 symbols account for 27% of Vizier cycle samples and 46% of
Cantrip's. Fetch stalls spread even further, across 673 versus 266 pages
for 90% of the samples. The largest individual Vizier function,
`stage_boundary_events_with_buffer`, accounts for only 2.8% of the fetch
stall samples. Sampling can attribute a stall to a nearby instruction.

Hardware branch stacks help group this dispersed cost by caller. The
following are inclusive shares of Vizier samples with the named frame
present. The stacks are shallow and can omit callers. The rows nest.

| Frame | Fetch stall samples | L2 load miss samples |
| --- | ---: | ---: |
| `run_state_based_transaction` | 51.0% | 53.8% |
| `stage_initial_mutations_with_buffer` | 34.9% | 38.2% |
| `stage_boundary_events_with_buffer` | 31.0% | 29.8% |
| `stage_with_controller_change_watch` | 16.6% | 19.0% |
| `EventTransaction::stage` | 8.7% | 13.6% |

Cantrip's `priority_options` appears in 41% of its fetch stall samples.
Vizier's `auto_pay` appears in 8% of its own. The engines split casting
and payment into different numbers of commands, so comparing command
names alone misses the work each engine does to advance the rules.

### How much does repeating nearby code help?

An isolated scheduling experiment used engine `8fc788ebe7` and the same
Cantrip revision. Prepare 24 independent 60-card games and an owned
command iterator per game. Split the games into groups of width W. For
each command index, advance every game in the group by one command
before moving to the next index. Finish a group before starting the
next. Keep the same submissions, Search history trimming and final
state assertions. Width one plays the games sequentially through the
same loop. This experiment left the ordinary timing harness unchanged.

A first run overlapped heavy validation and had unstable cycle counts.
The repeat on CPU 86 after the release build used three passes, rotating
the starting width through 1, 12 and 4. Each width used three rounds of
24 games per process and two event groups. The table reports medians
per game across passes.

| Width | Search cycles | Cantrip cycles | Search branch misses | Cantrip branch misses | Search fetch stalls | Cantrip fetch stalls |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 24.63 M | 18.41 M | 115,000 | 52,000 | 8.04 M | 3.85 M |
| 4 | 22.20 M | 17.44 M | 62,000 | 35,000 | 7.30 M | 3.61 M |
| 12 | 21.39 M | 17.52 M | 34,000 | 26,000 | 7.02 M | 3.55 M |

At width 12 Vizier retired slightly more instructions (18.25 million
against 18.06 million) and used 13% fewer cycles. Repeating each command
cut branch misses by 70%, yet the instruction fetch stall count was
still about twice Cantrip's. The scheduling change also affects data
locality and allocator reuse. Real search branches can diverge, so this
is a test of reuse potential, outside the single-game CPU target.

### Source changes and next measurements

Skip empty observer removals, player departures and combat membership
work. Only damage events enter the toxic counter path. Keep controller
observation, deadline expiry, knowledge changes and trigger ordering on
the shared path. A wider experiment that bypassed groups of observers by
event kind showed little extra benefit and would have duplicated rule
dispatch.

For a payment with no selected mana activations, read the player's pool
directly and skip enumerating battlefield sources at commit. Preserve
Forecast captures, special sources and player checks. Convert the life
payment choice before entering the cast finalizer. This consolidated
three generated function bodies into one in the measured build. Code
size alone does not establish a runtime gain.

Compare `400cdb22ab` with `8fc788ebe7` using the same harness from
`940900b35f` and the Cantrip revision above. The
[paired Search runner](../tools/engine-comparison/README.md#search-comparisons)
used CPU 28, four pairs, six timed rounds and 24 games per round at
each size. The table shows median thread CPU in milliseconds per game.
Both engines share a binary for each revision. Each ratio divides the
Search median by its own Cantrip control. No hardware counters ran
inside these processes.

| Cards | Search before | Cantrip before | Ratio before | Search after | Cantrip after | Ratio after |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 60 | 7.994 | 5.641 | 1.417 | 7.853 | 5.743 | 1.368 |
| 240 | 9.048 | 7.179 | 1.260 | 8.773 | 7.149 | 1.227 |
| 960 | 9.582 | 11.087 | 0.864 | 8.850 | 10.839 | 0.816 |

At 60 and 240 cards every individual process pair improved relative
to its control. At 960 cards three of four improved. The shared host
introduced variation in absolute times. At the measured Cantrip speeds
the 1.10 target still requires about 20% less Search CPU at 60 cards
and 10% less at 240 cards. A separate Production replay matched all
624 outcomes and state hashes across the three deck sizes.

The final counter check on CPU 13 compared those same two binaries at
60 cards. Alternate revisions three times using the first three counter
groups above. Each group measured three rounds of 16 games per engine.
For each revision, take the median per game within each capture, then
the median across the three captures.

| Per game | Search before | Search after | Cantrip in updated build |
| --- | ---: | ---: | ---: |
| Core cycles | 24.74 M | 23.84 M | 17.57 M |
| Retired instructions | 19.07 M | 18.03 M | 26.39 M |
| Instruction-cache misses | 743,690 | 689,247 | 367,172 |
| Fetch stall cycles | 7.55 M | 7.20 M | 3.29 M |
| Branch mispredictions | 118,070 | 114,175 | 52,367 |
| Stall cycles with a pending load | 5.72 M | 5.35 M | 2.98 M |
| Stall cycles with a pending L2 miss | 2.67 M | 2.50 M | 0.99 M |

The changes saved about 5.5% of retired instructions and 3.6% of
cycles. Fetch stalls still differ by 3.91 million cycles per game and
stalls with an outstanding L2 miss by 1.50 million. Both differences
persist across captures. These numbers describe the same shared host
at different times, so compare columns within each table.

## Event dispatch and grouped Search

The largest remaining opportunity appears to be how many rule handlers
each command enters. The December 15 measurements below cover one
nine-turn Bolt/Bears game. They support testing a smaller common execution
path. They do not predict the savings on a full catalog or a wide board.

### Proposed architecture

Select observers from data at the event boundary. Keep a single ordered
transaction, including the existing proposal, expiry, state-based fixpoint,
trigger placement and priority rules.

1. At pack admission and extension, record which rule families the
   definitions can supply, including granted abilities. Keep an exhaustive
   mapping from event kinds to the facts they may change, such as life,
   controller, zone and time. Each observer declares the facts it reads
   and whether it needs a before image. Keep rules with unknown dependencies
   enabled.
2. Maintain game-local indexes of active sources, permissions, scheduled
   effects and deadlines. Account for copies, grants, phasing, expiration
   and subgames. A pack can contain many rules absent from the game.
   Rebuild these derived indexes on restore and invalidate them on rollback.
3. Intersect the event's possible changes with live subscriptions. Run
   selected observers in the existing order with typed inputs. Preserve
   pre-event captures for departures and recheck live subscriptions after
   staging and after observer writes. Even a priority event can advance
   past a deadline. Keep the journal and all externally visible events.
4. In Checked mode compare the selection with the existing full traversal
   on independent state. Compare ordered events, provenance, pending
   decisions, trigger captures, errors, work accounting and rollback.
   Start with control history and delayed control watchers. For example,
   both control continuity and acquisition history can request a controller
   snapshot before the same mutation. Share the snapshot when the two
   eligibility checks agree. Preserve their distinct handling of newly
   created control effects. Measure full games, mixed search lines and
   large live boards before expanding to other families.

The aim is to keep common work in a short loop over a few typed operations.
New rules that reuse an operation would add data to the plan. Keep unusual
rule bodies out of that loop. Measure instruction delivery alongside data
misses and branch misses, since a large indirect dispatch table can trade
one cost for another.

### Live battlefield checks

The per-game static source index records which permanents might supply
triggers, keywords or continuous abilities or require state-based actions.
The index follows object writes and undo. Clones share its immutable result
until a write. A missing definition or an index error keeps the full path.

The shortcut admits ordinary single-face lands and creatures. Creatures
need fixed positive toughness above their marked damage. Damage from a
source with deathtouch always requires full derivation. So do copies,
tokens, face-down cards, special types, counters, grants, attachments,
retained effects and nonactivated abilities. Attack and block history may
stay on the object if the rules give the marker no characteristic delta.
The marker index separately tracks event deadlines so history that lasts
through a turn does not require rereading the marked objects at each event.

The state-based check also rules out tokens, prepared copies and potential
commander returns. It still checks player and team outcomes. Checked mode
compares the batch to full derivation. Payment tests the selected pool
before enumerating more sources unless an untap cost requires a specific
tap. Mana programs still execute. The same live-source check rules out
irrelevant permission, cost and output modifiers.

Eligible priority, usage, mana, combat, tap and same-turn events use the
regular event journal directly. Keep proposal checks, deadlines, land
plays, inherent abilities and step triggers. Turn rollover, controller
changes, phasing and the start of resolution retain their normal observers.
Other zones, last-known information and trigger ordering remain in scope.

#### Sequential Search results

We compared `cc2ded2c60` with `6bc2eb5789` using the
[same driver](../tools/engine-comparison/README.md#search-comparisons),
Cantrip `bf480c7c269f` and its Rust 1.98.0 release settings. Both used
the system allocator without extra compiler flags, profile feedback or
post-link changes. Each process ran four rounds of 16 games. Process order
alternated within each pack and deck size. We kept pairs only when the
sibling hardware thread was at most 5% busy during each process. The
60-card rows include a repeat on a second core. Each entry is the median
of process medians in thread CPU milliseconds per game. The ratio uses
Cantrip in the updated build.

| Catalog | Cards per player | Pairs kept | Search before | Search after | Cantrip after | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vertical | 60 | 7/29 | 8.305 | 6.499 | 6.386 | 1.018 |
| Vertical | 240 | 6/18 | 8.297 | 6.467 | 7.340 | 0.881 |
| Vertical | 960 | 6/15 | 9.462 | 7.520 | 11.700 | 0.643 |
| Supported | 60 | 8/40 | 10.647 | 6.634 | 6.356 | 1.044 |
| Supported | 240 | 6/17 | 11.099 | 7.152 | 7.664 | 0.933 |
| Supported | 960 | 6/13 | 12.225 | 8.106 | 12.110 | 0.669 |

Individual accepted 60-card Search/Cantrip ratios ranged from 0.978
to 1.036 on the vertical slice and 1.018 to 1.086 on the supported pack.
In a separate six-pair run during heavy compilation, Cantrip took over
11 ms at 60 cards on both catalogs. That run overstates the relative
speedup. The small battlefield here makes the absence checks useful.
Games with active effects or triggered permanents still need full queries.
Production hashing and checkpoints are outside the timed Search loop.

After the attack-history change, the additional combat, deadline and
observer checks reduced median paired 60-card Search CPU another 1.5%
on the vertical slice and 2.7% on the supported pack. Six of 32 and
five of 20 pairs respectively passed the sibling filter. Treat small
differences as estimates on this shared host.

The untimed replay compared all 624 submissions per catalog across the
three deck sizes. Production and Checked outcomes and canonical roots
agreed. Search matched command results and events before history trimming,
excluding hashes. The earlier vertical-slice trace and all 190 committed
roots in the supported 60-card game matched the updated build.

#### Instruction delivery after narrowing the observers

The 60-card hardware counters used three rounds of 12 games per process.
Each pair ran on the same core, selected for low activity before the
pair. Four pairs per catalog passed the same 5% sibling filter, from ten
attempts for the vertical slice and eight for the supported pack. Counts
are medians per game. Fetch stalls overlap other events.

| Catalog and engine | Instructions | Cycles | Instruction cache misses | Fetch stalls | Branch misses |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vertical before | 16.38 M | 22.60 M | 654,000 | 6.96 M | 112,000 |
| Vertical after | 12.42 M | 17.81 M | 518,000 | 5.60 M | 98,000 |
| Vertical Cantrip after | 26.34 M | 17.92 M | 374,000 | 3.71 M | 52,000 |
| Supported before | 24.20 M | 30.29 M | 808,000 | 8.33 M | 137,000 |
| Supported after | 13.00 M | 18.21 M | 501,000 | 5.25 M | 109,000 |
| Supported Cantrip after | 26.29 M | 17.36 M | 363,000 | 3.39 M | 52,000 |

The engine executed fewer instructions and incurred fewer fetch stalls.
The hot code still spans many pages. Separate captures on CPU 24 used
12 rounds of 20 games and `search-footprint.py` with 10,000 samples per
draw. The 4 KiB pages covering 90% of cycle samples went from 587 to
600 on the vertical slice and 545 to 607 on the supported pack. Cantrip
used 188 and 189 pages in the updated builds. Removing repeated visits
can redistribute samples across the remaining code. These counts measure
where CPU time is spent across the executable.

### Priority handoffs and battlefield counts

The supported catalog exposed work hidden by the vertical slice. Ascend
and Storied both looked through every object to find permanents, including
cards still in libraries. With these rules in the pack the cost grew with
events times objects, even if the battlefield stayed small. In
`1fb0633b12` both count observers visit the active game's battlefield
regions and their containers. They still use current characteristics and
exclude phased-out permanents. Checked compares membership with the old
object traversal. This uses existing zone membership and adds no mutable
index to a search copy.

Separately, `da132cfb04` handles settled priority handoffs through the
event journal directly. Of 510 events in the vertical slice, 191 changed
priority, including 76 handoffs and 27 final grants. The shortcut only
applies when moving priority and advancing the event cursor cannot cause
other work. Checked keeps the full traversal. Retained effects, relevant
deadlines and pack-wide observers can all require that traversal. The
supported catalog enables those observers even in this Bolt/Bears game.

Compare engine `09e2d949fa` with `1fb0633b12` using the native profile
and Cantrip revision above. The [comparison tool](../tools/engine-comparison/README.md#search-comparisons)
now has a `supported-pack` feature for reproducing the second workload.
Measurements used the same driver on both sides of each comparison,
with an untimed state hash probe in the supported version. All 624
vertical-slice Production outcomes and hashes matched. The 208 Production
hashes for the supported 60-card game also matched.

Median thread CPU milliseconds per sequential game follow. The vertical
slice ran five alternating process pairs on CPU 20 with five rounds of
20 games each. The 8,640-card supported pack ran four pairs on CPU 18
with four rounds of 12. The last column divides updated Search by
Cantrip in the same build.

| Pack | Cards per player | Search before | Search after | Cantrip before | Cantrip after | Ratio after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vertical | 60 | 8.680 | 8.493 | 6.465 | 6.404 | 1.326 |
| Vertical | 240 | 9.053 | 8.819 | 7.833 | 7.775 | 1.134 |
| Vertical | 960 | 9.933 | 10.065 | 12.374 | 12.847 | 0.783 |
| Supported | 60 | 11.080 | 10.630 | 6.554 | 6.211 | 1.711 |
| Supported | 240 | 13.054 | 11.179 | 7.563 | 7.859 | 1.422 |
| Supported | 960 | 21.697 | 11.904 | 11.901 | 11.846 | 1.005 |

The supported timings repeat a run during compilation where the 240-card
Cantrip control drifted from 11.59 to 7.81 ms. The repeat still shows
host noise. Treat small differences cautiously. On separate 60-card runs
with at most 5% sibling activity, median paired Search CPU fell 3.65%
on the vertical slice (5 of 20 pairs retained) and 3.26% on the supported
pack (6 of 17). At that point both 60-card games still missed the 10% target.

The supported pack instruction counts isolate the scaling change.
Each entry gives millions retired per Search game, taking the median of
three runs of three rounds of 16 games on CPU 21.

| Cards per player | Before | Priority only | Both changes |
| ---: | ---: | ---: | ---: |
| 60 | 26.104 | 26.047 | 24.201 |
| 240 | 35.970 | 35.938 | 25.350 |
| 960 | 75.389 | 75.435 | 29.843 |

Increasing decks from 60 to 960 added 5.64 million instructions per game,
down from 49.29 million. This removes about 89% of the incremental work.
The remaining gap on small decks still includes instruction delivery.
Across 33 vertical-slice 60-card counter pairs of three rounds of 24
games, Search retired 17.35 then 16.41 million instructions. Only two
pairs met the 5% sibling threshold. In those pairs instruction-cache
misses were about 615,000 then 614,000 and fetch stalls 5.97 then 6.10
million cycles, compared with 3.11 million for Cantrip in the new build.

Three pairs of 28-round captures used 32 games per round and 15 draws
of 20,000 samples each. The median number of 4 KiB pages covering 90%
of cycle samples rose from 619 to 649 and fetch stall pages from 697 to
746. Sibling activity varied across builds. There is no evidence yet of
a smaller active code footprint. In a supported-pack capture, repeated
characteristic memo lookups and Storied counts stood out even without
a source of either keyword in play. Test whether live sources, copies
and grants can rule out both observers before reading characteristics.

### Control observer results

The first dispatch change helped when most retained effects were
irrelevant. It did little for the nine-turn game. Expanding the index
to every observer is unlikely to close the measured gap on that path.

In `8c004eec35` acquisition history and control continuity share a
pre-event controller snapshot. The two post-event reads stay separate
because history markers can advance past an expiry. New control effects
supply their own timestamp. Without retained effects, the catalog profile
and the game's static source index can rule out control modifiers.
Direct changes and incoming sources still go through event selection.
In `b268ddd01f` the game-local effect index also stores delayed trigger
IDs by schedule. Flow, duration and subject checks remain live.
Checked execution compares both snapshot requests with the previous
selectors and compares the ordered watcher IDs with a full traversal.

Compare `a4191b83b6` with `b268ddd01f` on the same Xeon and Cantrip
revision as above. Both used the native release profile, system
allocator, no additional flags, no profile feedback and no post-link
changes. The table gives median thread CPU milliseconds per game.
Each process ran four timed rounds of 16 games. Alternate process order
and take the median of six process medians per build. Keep a pair only
when the sibling hardware thread was busy at most 5% of the time during
each process. Other activity on the shared host can still affect results.

| Cards per player | Search before | Search after | Cantrip before | Cantrip after | Ratio before | Ratio after |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 60 | 8.636 | 8.553 | 6.506 | 6.443 | 1.327 | 1.327 |
| 240 | 8.711 | 8.690 | 7.661 | 7.632 | 1.137 | 1.139 |
| 960 | 9.859 | 9.966 | 12.243 | 12.332 | 0.805 | 0.808 |

CPU 20 needed 7, 6 and 11 pairs respectively. Search won three of
six retained pairs at 60 cards. A repeat with the standard paired
runner on CPU 23 kept all six pairs of six rounds of 24 games. At 60
cards the Search to Cantrip ratio moved from 1.310 to 1.309 and at
240 from 1.192 to 1.181. All 624 Production outcomes and state hashes
matched across the three deck sizes.

On CPU 17 two additional 60-card probes enabled
acquisition history, first by adding a reader to the small catalog
and then by using the 8,640-card supported pack. Each needed 13 pairs
and produced nine history markers and identical Production hashes
across revisions. Search took 8.005 then 7.995 ms with the added reader
and 10.583 then 10.666 ms with the supported pack. Separate counters
showed 1.8% and 0.8% fewer retired instructions respectively.

The clearest gain came from a three-permanent puzzle. Resolve a
temporary loan of an artifact with a delayed loss-of-control trigger.
Vary the number of unrelated grants of flying on another creature.
Time two priority passes on independent copies of the resulting position.
With 32 and 128 unrelated effects the median paired CPU change was
−5.1% and −7.1%. Both improved in all six retained pairs. With zero
it was +1.6%. Timing the creation and resolution of one, four and eight
loans instead gave +1.3%, +0.8% and +0.5%. These local probes used CPUs
16 and 19, six timed rounds per process and the same sibling filter.
Every final position matched across builds.

At 60 cards, four of nine counter pairs on CPU 18 met the sibling
threshold. Each process counted three rounds of 24 games per engine.
Median Search cycles stayed at 22.87 million per game. Retired
instructions fell from 17.40 to 17.36 million, instruction-cache
misses went from 655,000 to 674,000 and fetch stalls rose from 6.58
to 6.84 million cycles. The controller observation function shrank
from 8,842 to 7,660 bytes and the outer staging function from 24,805
to 17,668. The executable's entire `.text` section grew by 448 bytes
to 26,259,843. Function sizes alone miss work moved into callees.

Five separate pairs of 60-card captures used 24 to 32 rounds of 32 games.
The footprint tool sampled 20,000 addresses per event in each of 15
draws. Across captures the median number of 4 KiB pages covering 90%
of cycle samples moved from 613 to 611 and the corresponding 64-byte
region count from 4,492 to 4,557. Fetch stall samples covered 692 then
689 pages. These captures include concurrent builds and varying sibling
activity. They show no consistent reduction in the active code footprint.

### Single-game results

Compare `91333ca822` and `632f3ea282` with the same sequential harness
from `91333ca822` and Cantrip `bf480c7c269f`. Both use Cantrip's ordinary
release profile, the system allocator and no additional flags, profile
feedback or post-link changes. CPU 36 ran four alternating process pairs,
six measured rounds of 24 games per process. Each engine used the same
initial transcript and final state across revisions. The cross-engine
checks cover 152 priority boundaries, 208 Vizier submissions, 182 Cantrip
answers and final life 18 and −1. Values are median thread CPU milliseconds
per game. The ratio uses the Cantrip control in that column's build.

| Cards | Vizier before | Cantrip before | Ratio before | Vizier after | Cantrip after | Ratio after |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 60 | 8.547 | 6.325 | 1.351 | 8.333 | 6.306 | 1.321 |
| 240 | 8.989 | 7.215 | 1.246 | 8.664 | 7.315 | 1.184 |
| 960 | 9.906 | 11.979 | 0.827 | 9.627 | 12.045 | 0.799 |

Skipping empty follow-ups, using typed damage history, caching Ascend
and Storied IDs, and separating phasing releases in `ca57f73626` saved about 3.8%
at both 60 and 240 in an isolated comparison. With the memo changes alone, CPU time
moved from 8.946 to 8.868 ms at 60 and from 9.124 to 9.136 at 240.
These two experiments each used three pairs of four rounds of 24 games
on CPU 58. The host was shared and validation was in progress. Treat
the memo CPU effect as unresolved.

The memo keeps short object lists inline, bypasses empty layers when
safe for forks and flattens with one cumulative exclusion set. In a
separate allocation build, adding this to the event changes reduced
60-card allocations from 7,550 to 7,257 and requested bytes from
1,647,490 to 1,620,344 per game. At 240 the reduction was also about
293 calls. Medians use three rounds of 12 games. The counter wraps
the system allocator. Timings above exclude this instrumentation.

### How much code executes?

The [footprint tool](../tools/engine-comparison/README.md#search-hardware-counters-on-linux)
compares separate captures on CPU 77 with 24 rounds of 32 games at 60
cards. The periods were 350,029 for cycles and 95,003 for fetch stalls
(Broadwell event 0x80, mask 0x4). Each cell is the median smallest set
covering 90% of 20,000 samples over 15 draws. Each address region is
aligned to its own size. Symbols are ranked independently. These samples
measure concentration of execution and cannot measure exact resident bytes.

| Cycle samples | 64-byte regions | 256-byte regions | 4 KiB pages | Symbols |
| --- | ---: | ---: | ---: | ---: |
| Vizier before | 4,589 | 2,510 | 633 | 851 |
| Vizier after | 4,627 | 2,540 | 627 | 852 |
| Cantrip in updated build | 1,642 | 792 | 202 | 196 |

The boundary loop shrank from 26,321 to 24,805 bytes, while the
controller observation routine grew from 6,802 to 8,842 bytes in the
same sequential builds. Their sizes alone miss the much wider cost
of the functions they call. Fetch stalls in the updated build spread
across 735 pages for Vizier versus 274 for Cantrip. Even at 64-byte
granularity Vizier needed 4,804 regions versus 2,132. A narrower
execution path could address both the number and spread of routines
visited. The local changes above saved work with little change in the
sampled footprint.

### Interleaving search lines

`MagicEngine::run_search_group` lets a policy advance independent
disposable Search positions on one thread. It preserves pending receipts and
lets other lines continue when one finishes or fails. Existing policies
keep their move order. The [comparison harness](../tools/engine-comparison/README.md#search-comparisons)
at `213f107d0d` accepts `--group-width` for both engines. The repeat
on CPU 4 rotated the order of sequential play and widths 1, 4 and 12
over four passes of five rounds of 24 games. Width one includes scheduling.
The first run overlapped heavy validation and produced unstable timings,
including a 60-card sequential median of 11.17 ms on CPU 5. The table
uses the repeat. Each cell gives Vizier / Cantrip milliseconds per game.

| Cards | Sequential | Width 1 | Width 4 | Width 12 |
| ---: | ---: | ---: | ---: | ---: |
| 60 | 8.205 / 6.284 | 8.123 / 6.256 | 6.911 / 5.727 | 6.824 / 6.121 |
| 240 | 8.576 / 7.348 | 8.384 / 7.185 | 7.614 / 7.133 | 7.059 / 6.939 |
| 960 | 9.075 / 11.394 | 9.183 / 11.741 | 8.237 / 11.556 | 7.592 / 11.234 |

A separate 60-card diagnostic began line i after playing the first
`floor((i % 12) * command_count / 12)` commands outside timing. Every
line then played to its verified final state. The workload per engine
stays fixed as width changes. The two engines have different command
boundaries, so compare widths within each engine. CPU 24 ran four passes
of five rounds of 24 lines. Vizier took 4.721, 4.999 and 5.051 ms per
remaining line at widths 1, 4 and 12. Cantrip took 3.575, 3.726 and
3.764 ms. The benefit depends on positions doing similar work together.
Keep grouping optional and measure the actual policy before adoption.

For the 60-card counter repeat on CPU 1, each of three passes used two
counter groups in separate processes, three rounds of 24 games per
process and no multiplexing. The table shows medians per game across
passes. The first four rows use the original sequential harness. The
width rows use the grouped harness. Counts marked M are millions and
counts marked k are thousands. Stall counts can overlap.

| Engine and schedule | Cycles | Instructions | Instruction misses | Fetch stalls | Branch misses | Stalls with a pending load | Stalls with a pending L2 miss |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Vizier before | 24.31 M | 18.06 M | 720 k | 7.57 M | 115 k | 5.67 M | 2.79 M |
| Cantrip before | 17.95 M | 26.35 M | 373 k | 3.68 M | 53 k | 3.20 M | 1.10 M |
| Vizier after | 23.46 M | 17.39 M | 657 k | 6.89 M | 115 k | 5.70 M | 2.68 M |
| Cantrip after | 17.92 M | 26.35 M | 374 k | 3.74 M | 52 k | 3.11 M | 1.11 M |
| Vizier width 1 | 23.52 M | 17.40 M | 677 k | 7.13 M | 115 k | 5.62 M | 2.61 M |
| Cantrip width 1 | 18.15 M | 26.35 M | 376 k | 3.73 M | 53 k | 3.36 M | 1.16 M |
| Vizier width 12 | 20.07 M | 17.56 M | 574 k | 6.24 M | 34 k | 5.14 M | 2.49 M |
| Cantrip width 12 | 17.82 M | 26.34 M | 367 k | 3.64 M | 26 k | 3.59 M | 1.36 M |

The sequential changes reduced instruction-cache misses by about 9%.
Stalls with a pending load were flat. Grouping 12 identical lines cut
branch misses by about 70% relative to width one. The remaining gap in
fetch stalls is 2.60 million cycles per game even with that reuse.

The workspace passed 7,853 tests and four doc tests. Both release-only
tests passed separately, including the 10,000-card capacity gate. All
19,415 compliance cases passed through both normal and PlayerView
execution. The 624 production roots across the three deck sizes matched
the previous trace. Workspace and harness Clippy and formatting passed.

## Trigger cleanup, blocking and canonical SHA-256

The December 2026 pass used the [matched game benchmark](../tools/engine-comparison/README.md)
to isolate search and production costs with fixed commands, hash profile
and replay contract. A second benchmark exercised large blocks because the
nine-turn game has few combatants even when its libraries grow.

### Scans during play

In a Linux `perf record -e instructions:u` sample, once-per-turn trigger
cleanup rose from 5.3% of search instructions with 60-card decks to 38.3%
with 960-card decks. Each cleanup during state-based actions visited every
object, including both libraries. Cleanup now visits objects from the
existing designation index, in global object order. Debug tests compare that
list with a full scan. The index retains its existing change tracking, undo
invalidation and verification.

Block declarations look up defenders and bands in a temporary index.
The declaration validates blocker counts once, including menace and stronger
minimums. Forced blocking, random assignment and simulation payment queries
reuse whole bands when pricing blocks. At payment completion the engine marks
surviving attackers as blocked before discarding blockers that left. Trigger
filters share the reverse list of blockers built in declaration order.

Combat history used two scans of a growing list per pair. Each player's
existing designations now seed a set of live pairs for this turn and the
maximum occurrence ID across all turns and kinds. New records still follow
declaration order. With H prior designations and P pairs for one player,
deduplication and ID assignment take O((H + P) log(H + P)) in the worst
case, down from O(P × (H + P)).
Repeated pairs allocate no IDs. The history test covers a prior turn, a
repeated pair, ID exhaustion and replay.

A separate release microbenchmark called both versions of
`combat_opponents::record` with two players, empty history and one distinct
attacker per blocker. It compared the complete event vectors before timing.
These are median wall times over three runs of seven alternating samples,
with ⌊30,000 / pairs⌋ calls per sample. The extra set costs
77 ns at eight pairs. The 1,024-pair case is about 15 times faster.

| Pairs | Before | After |
| ---: | ---: | ---: |
| 8 | 311 ns | 388 ns |
| 64 | 5.14 µs | 2.99 µs |
| 256 | 68.28 µs | 17.40 µs |
| 1,024 | 1.34 ms | 90.28 µs |

### Production hashing

On this Xeon E5-2696 v4, software SHA-256 accounted for 80% and 89% of
sampled production instructions at 60 and 960 cards. The CPU supports AVX2
and lacks SHA extensions. Linux x86-64 builds now use the native SHA-256
implementation in `ring`, which requires a C toolchain to build. Other targets
keep `sha2`. Both consume the same buffered canonical bytes. The streaming
test computes an independent `sha2` reference across block boundaries.
Commit roots, continuation fences, replay and the cardpack format are
unchanged. Hardware with SHA extensions can show different gains.

### Matched games

Compare `021321e1a0` with `f545d7ce08`, using Cantrip `bf480c7c26` for
both. Each release build runs the same nine-turn Bolt/Bears scenario, with
208 Vizier submissions, 182 Cantrip answers and 152 matched priority passes.
Both games end at 18 and −1 life. A separate replay compared the outcomes
and committed roots after each submission. All 624 pairs matched across
the three deck sizes.

The table reports median thread CPU in milliseconds per game. Both
binaries ran on logical CPU 62 in baseline, candidate, candidate, baseline
order at each size. Use `--games 12 --rounds 3 --branches 1` and
`--deck-size` 60, 240 or 960. Each median covers six timed rounds. The
Cantrip column shows the control from the two builds.

| Cards per deck | Production before | Production after | Search before | Search after | Cantrip before / after |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 60 | 35.88 | 27.37 | 9.21 | 9.27 | 6.25 / 6.29 |
| 240 | 72.22 | 48.27 | 10.30 | 9.35 | 7.28 / 7.30 |
| 960 | 206.89 | 133.13 | 13.47 | 10.51 | 11.86 / 11.97 |

Production CPU per game fell 24%, 33% and 36%. The 60-card search
difference was under 1%. Larger searches improved 9% and 22%. In an
unpinned run during compilation, Cantrip medians varied by up to 26%
between the two builds. With one fixed CPU the control stayed within 1%
at every deck size.

Linux `perf stat -e instructions:u` provides a separate check on work.
For this check, a temporary driver called the [engine-profile loop](../tools/engine-comparison/src/bin/engine-profile.rs)
a fixed number of times. Subtract a one-game run from a 13-game run,
then divide by 12 to remove startup and transcript preparation. The loop includes
initial clones and disposal, which the timing harness excludes.

| Cards per deck | Production, million instructions | Search, million instructions |
| ---: | ---: | ---: |
| 60 | 197.5 → 140.1 | 20.3 → 19.2 |
| 240 | 469.3 → 320.6 | 24.3 → 20.3 |
| 960 | 1,556.0 → 1,041.8 | 40.4 → 24.9 |

The remaining production cost still scales with the size of changed
hash sections. A finer-grained object tree would change the hash profile
and needs a separate compatibility decision. Forced-blocking searches
can still visit many legal combinations when restrictions interact.

## Recipient disclosure and payment quotes

Knowledge export previously rebuilt a region's retained visibility for every
card in it. It now derives visibility once and walks the visible cards in
physical region order. It also subtracts positioned copies from the library's
known membership in one pass. Draw-selection queries check the pending
decision kind before validating the resume fence for a library selection.

The recipient payment frontier already calculates unpaid mana to order its
prefixes. It now uses the life cost from the same quote to decide when a prefix
can stop spending resources. Payment projection uses one quote for both the
remaining mana and the life in the prompt. The planner validates each dequeued
prefix before enumerating its actions, so sibling staging calls share that
proof. Whole-payment outcomes still undergo the cost-boundary checks.

On the granting-counter fixture, Callgrind measures retained visibility at
473 million instructions in `73ac74bd6a` and 102 million after the disclosure
and draw-selection changes. Total fixture instructions fall from 3.46 to
2.83 billion. The two executions return identical responses.

| PlayerView fixture | Baseline CPU | Candidate CPU |
| --- | ---: | ---: |
| Dance of Many | 1,295 ms | 1,029 ms |
| Granting counter independent copies | 1,755 ms | 1,190 ms |
| Fixed or chosen mana kinds | 757 ms | 686 ms |
| Assist restores caster land count | 777 ms | 663 ms |

Each result is the median warm request from three alternating pairs of
release builds with the same fixture bytes and pinned pack. The responses
match byte for byte. Callgrind counts 4.28 to 3.62 billion instructions in
Dance of Many and 3.01 to 2.52 billion in the mana-kinds case. AutoPay still
accounts for 75% of Dance of Many's execution instructions across 1,044
expanded prefixes and 768 whole-payment evaluations.

The first 96 fixtures ordered by SHA-256 of their paths relative to
`compliance/cases` take 11.58 to 9.70 billion median warm PlayerView
instructions over three alternating release pairs. All sampled responses
match byte for byte. The final release binary also matches 14 focused
fixtures covering hidden knowledge, draw replacements and payment on each
boundary.

The complete release corpus returned the same 19,122 passing verdicts on
each boundary. This suite run overlapped a host load above the CPU count.
PlayerView p95 was 173 ms and six cases exceeded one CPU second. The paired
measurements above control for the changing load more closely. The final
engine library run passed 2,218 tests with one ignored. Formatting, Clippy
and the card-scale architecture check passed.

The Rust adapter library passed 940 tests and failed 60. The same 60 fail
on the pre-optimization binary. They include the missing `@pump` fixture
definition, the Aura mana packet failure reached by
`single_and_batch_results_are_identical`, and stale characterization hashes.
For the first characterization shard, the computed hashes match across
binaries and both disagree with the recorded hashes.

The repair refreshed 24 event-chain hashes, retained the command traces and
restored the printed-card inputs and explicit choices used by the packet
counterexamples. The adapter and engine libraries passed 998 and 2,218 tests
respectively, with no ignored tests. Seven printed compliance cases passed on
both boundaries before their duplicate Rust runs were removed.

The parser's typed overlay checks share a focused basic-land pack. The
45 affected tests took 49.3 to 36.4 user CPU seconds with eight test threads
and retained their compile and rejection assertions. Each generated template
proof now builds its foundation-case index once. The attack-pump, draw and
explore generators produced byte-identical output in 2.5 seconds combined,
down from 12.5 seconds in the same diagnostic run.

On six slow adapter tests, fixture reuse and test-profile optimization of
`vizier-magic-wire` reduced user CPU from 552.6 to 368.4 seconds. Both runs
used seven libtest threads on the shared development host and passed the
same selection. An experiment that also optimized the engine and adapter took
183.0 user CPU seconds for the tests and 312.6 wall seconds to rebuild the
changed crates. The test profile enables the wire optimization to limit the
added build cost.

With the selected profile, all 998 adapter tests passed in 182 wall seconds
on the shared host. The run used 20 libtest threads and started the long
retained-cost group in a separate process. The same schedule took 188 wall
seconds before the changes. The engine library passed all 2,218 tests in
126 wall seconds.

### Independent recipient fixture tests

The Raid test used to call 19 helpers for other mechanics before running its
five Raid cases. Profiling counted 130 cases on each execution path and
1,240 independent recipient audits. Detain took 28.3 seconds, Forecast took
12.4 seconds and the Raid fixtures took 2.7 seconds after setup. The first
helper paid for cold grammar setup. The new test entries let the runner
schedule the existing assertions in their owning modules. Detain still
audits both recipients at every observed boundary in all 12 cases.

On the development host the former single entry took 80 seconds in a cold
test process. The same checks took 33 seconds with eight libtest threads
after the split and 23 seconds with test-profile optimization of Oracle
Grammar and its Tabnas dependencies. On matching source, the cold Aura
check improved from 21.3 to 11.2 seconds. A separate run using the normal
Rust runner's batch boundaries took 52 seconds with eight workers for the
11 batches containing these tests, which also ran 66 neighboring tests.
The first profile experiment took 88 seconds to rebuild the parser crates
and adapter. A later adapter-only rebuild took 30 seconds.
The full adapter library run passed all 1,019 tests in 150 wall seconds
with 20 libtest threads on the shared host.

## Baseline Rust failures

The full engine test run after `b01cf96b9c` exposed three failures. Each
reproduced with the same error on the unchanged `2663e947de` baseline.

| Test | Finding | Status |
| --- | --- | --- |
| `granted_riot_on_physical_meld_reconstructs_chooser_root` | The fixture used a player-scoped battlefield. The shared battlefield lookup reaches the independent-root proof and both Riot outcomes pass. | Fixed in `023e4175e6` |
| `rhythm_grants_riot_to_face_down_cast_without_revealing_printed_riot` | The test used unlimited mana, which portable roots reject. Three printed Islands pay the Disguise cost and the exact recipient-root proof passes. | Fixed in `023e4175e6` |
| `the_bench_boards_keys_are_what_they_were` | The current encoder reproduces all six recorded vectors with the pack from `56cbc80466`. The published pack in `e01fbc8aa5` moved them. | Vectors refreshed in `57a00fd1dc` |

## PlayerView observation fence

The trace for `foundation.effects.granting_counter_independent_copies`
attributes 414 million of 4.40 billion instructions to copying 557 engine
records during PlayerView observation. Each copy grows with the committed
journal and command receipts. The compliance boundary now checks its
validated observations using the engine's position fence. The fence covers
the current state, the pending decision's resume hash, boundary progress,
retained journal length and projection metadata. Its size and comparison
cost stay fixed as the journal grows.

Observation misses still export, encode, decode and validate both recipient
views. Action binding and dispatch retain their current-position checks.
Scripted binding queries the acting recipient directly from the engine,
removing the hypothetical engine copy from that path.

Three alternating release pairs produced byte-identical responses. The
granting-counter case fell from 1,865 to 974 ms of median CPU time after
batch admission. A separate alternating hardware-counter run measured
4.31 to 3.36 billion instructions and 1,415 to 1,086 ms of user CPU.
Song of the Dryads and the Lightning Bolt control showed little change
in the paired CPU measurements.

Callgrind counted 4.40 billion execution instructions before and 3.46
billion after, with no calls to copy the engine record in the new trace.
Projections still consume 1.26 billion inclusive instructions and full
state hash construction consumes 839 million.

Both release compliance paths passed all 19,122 cases with the same
verdicts. The eight-worker PlayerView run still had five cases above one
CPU second. Its slowest case took 1.87 seconds. The full engine test run
passed 2,218 tests with one ignored, and both observation-cache tests passed.

## Checked compliance derivation

The baseline after the first December pass still spent 4.46 CPU seconds
executing Song of the Dryads through PlayerView. The Callgrind trace of that
case attributes most execution work to characteristics read while building
legal actions and planning mana payment. Checked execution re-derived the
same cached characteristics for every read, and each reference derivation
could repeat the verification of its inputs.

Checked execution now verifies each characteristic answer once for the
state's mutation epoch. The first check follows the same verification
rules for every cached input. An inherited answer is checked again after
the state changes, including cursor events that preserve the derived
epoch. A cached read also reports whether its derivation depended on the
board, so a consumer cannot accidentally claim an isolated dependency.
The storage tests count reference evaluations across repeated accesses
and reject a deliberately stale inherited value.

| Fixture and execution path | Before | After |
| --- | ---: | ---: |
| Song of the Dryads, native | 1,430 ms | 115 ms |
| Song of the Dryads, PlayerView | 4,525 ms | 470 ms |
| Duskrider Peregrine, PlayerView | 3,368 ms | 807 ms |
| Call of the Nightwing, independent recipient-root audit | 2,811 ms | 490 ms |
| Lightning Bolt foundation control, PlayerView | 15.8 ms | 13.6 ms |

These are median process CPU intervals across three alternating pairs of
release adapters, relative to `2663e947de`. The clock starts after the batch
worker has admitted the pinned pack. The fixture responses are byte-identical.
Callgrind counts 27.80 billion execution instructions before the change and
1.87 billion after. Static contribution matching falls from 23.99 billion
inclusive instructions to 408 million. Projection still accounts for 58% of
the remaining traced work.

The eight-worker release suite passes all 19,122 cases on both paths with
identical verdicts. PlayerView p95 CPU drops from 195 ms to 161 ms and p99
from 473 ms to 334 ms. Cases above one CPU second fall from 48 to five.
The longest remaining PlayerView case exercises multiple turns of granted
abilities and takes 2.01 CPU seconds in the suite. Its trace spends 51% of
execution instructions in recipient observation and 19% rebuilding state
hashes. On the native path, the eight cases above one second all initialize
the Oracle Grammar overlay compiler. The Cleave controller case takes
about 3.3 CPU seconds on its first PlayerView request and 15 ms on the
second. The cold profile points to grammar index initialization. The 0.20.1
compiled table loader also rebuilds those indexes and takes about four CPU
seconds in a standalone probe.

## December compliance follow-up

The October work and the matched Cantrip harness are retained in the
[comparison guide](../tools/engine-comparison/README.md) and
[results](../tools/engine-comparison/RESULTS.md). The December pass profiles
current compliance against release baseline `8a3babe91a`, with the same
schema-240 cardpack and fixture bytes before and after.

Song of the Dryads spends CPU in cost planning, which derives layered
characteristics and checks for abilities that trigger on activation. The
engine now shares immutable early characteristics through its existing
epoch memo, reuses activation-trigger presence within the same board epoch
and flow, and skips ability-loss analysis when both removal paths occur
after the contribution starts. Checked mode still compares cached answers
with fresh derivations. Cases keep their original rules, inputs, assertions
and recipient audits.

| Four cases per release process | Baseline CPU | First candidate CPU | Host instructions |
| --- | ---: | ---: | ---: |
| Song of the Dryads, native | 9.96 s | 6.41 s | 49.14 → 40.51 billion |
| Song of the Dryads, PlayerView | 23.90 s | 20.60 s | 146.72 → 119.91 billion |
| Call of the Nightwing, recipient-root audit | 13.76 s | 11.93 s | 78.42 → 68.27 billion |
| Duskrider Peregrine, PlayerView | 17.18 s | 15.31 s | 89.62 → 80.21 billion |

Each row is the median of three alternating pairs on Linux with process CPU
and hardware instruction counters. All observations are byte-identical.
Times include one cardpack admission per process. The empty-process control
executes 6.57 billion instructions and uses about 1.2 CPU seconds on both
builds. The Call of the Nightwing fixture explicitly requests the independent
recipient-root audit, which runs through PlayerView in both suite selections.

Cold fixture compilation explains a separate set of outliers. The first
Cleave controller case uses about 3.2 CPU seconds after batch startup.
The same worker answers subsequent requests for that case in about 10 ms.
The typed overlay compiler and verifier own the first-request cost.

### Structural scan reductions

The characteristic index groups dynamic attachment effect parts by source
and joins them to attachments in one game-local relation pass. Previously
each effect traversed the same relation collection. Checked reconstruction
retains its independent per-effect scan. The scaling regression measured
64 relation visits for 32 effects and 64 relations, compared with 2,048
visits in the reference, with identical indexes.

Ability-removal analysis uses the static source index's removal candidates
when their active abilities are covered by the printed-source analysis.
Potential grants and Checked derivation retain the broader candidate set.
The index validator checks that each active removal source is covered
when using the narrower set.

With both structural changes, three alternating single-case Song of the
Dryads runs reduce PlayerView instructions from 35.01 to 34.64 billion
relative to the first candidate. The observations match byte for byte.

The complete eight-worker release suite passed all 19,122 cases in each
mode with the same verdicts. Measured case CPU totals were 489 to 443
seconds natively and 1,186 to 1,079 seconds through PlayerView. The
slowest final case was Song of the Dryads at 4.46 CPU seconds, down from
5.60. Neither complete run exceeded six CPU seconds per case. These
suite runs had different host load. Use the alternating instruction
measurements for the controlled comparison.

Permanent-set conditions still scan the match's object directory before
filtering for their game's permanents. Jetmir's cumulative bonuses exercise
that path repeatedly. A game-local battlefield selection in canonical ID
order would remove off-battlefield and foreign-game visits. The next
complexity check should hold the battlefield fixed, grow the libraries
and compare visits and outcomes against the existing scan.
When a contribution's threshold depends only on its source and the
current layer, compute the count once in that layer pass and apply the
result to the matched set. Evaluate target-dependent conditions with
their individual operands.

### Matched Cantrip workload

The current nine-turn harness ran seven rounds of 40 games for each deck
size against Cantrip `bf480c7c26`. It matched 152 priority boundaries,
with 208 Vizier submissions and 182 Cantrip answers.

| Deck size | Vizier Search CPU/game | Cantrip CPU/game |
| --- | ---: | ---: |
| 60 | 8.95 ms | 6.25 ms |
| 240 | 9.86 ms | 7.24 ms |

These medians measure the first December optimization build on the shared
Linux host. Search CPU parity remains open.

## October Cantrip investigation

Branch: `codex/engine-performance-20261028`.

Wrap-up integrates `origin/main` at `e1db150d45`. The final small-memo-table
trials are rejected: sorted tables add 1.28%/1.41% Search instructions at
60/240 cards, while unsorted tables add 1.66%/1.86%, despite lower retained
memory and faster isolated small-table lookups. Both runtime experiments are
removed; their patches, measurements and validation remain in the
[report](../tools/engine-comparison/RESULTS.md#small-memo-table-trials-rejected).
The retained performance runtime before integration is `f1129fc30f`.
Earlier throughput and instruction measurements below predate this main merge;
they do not establish performance of the integrated card-support baseline.
See [integration checks](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/main-wrap-up/validation.json).

The latest retained [thread-local Search event buffer](../tools/engine-comparison/RESULTS.md#thread-local-search-event-buffer)
removes 264 allocations and 403,248 requested bytes per game at 60/240 cards.
Alternating batched comparisons show 2.35%/2.16% fewer Search instructions,
with every pair improving and about 0.06% variation across candidate processes.
No thermal gate is needed. Search uses 21.096/22.329 million instructions/game
versus Cantrip's 16.901/19.817 million, or 1.248×/1.127×.

The buffer adds no engine field, retains only empty capacity, and excludes
Checked/Production modes. Eight 512-game memory runs remain stable: Search
retains 5,952 more requested bytes per thread, bounded at 15,872 on this build;
Production is unchanged. The Search batch peak falls 8,928 bytes. All 35 targeted
tests, 836 fingerprints, final formatting and workspace/harness Clippy pass.
No codec, event, hash or rollback policy changes. Retain the measured work and
allocation reduction without claiming a CPU speedup: validation overlaps the
comparison and the 240-card run throttles. CPU parity remains open.

The [instruction-count harness and memo audit](../tools/engine-comparison/RESULTS.md#process-instruction-counts-and-memo-work)
allow optimization work under thermal throttling. Optional macOS process
counters measure the same raw-game closures without adding engine profiling.
The pre-buffer Search baseline takes 21.675/22.931 million instructions per game at 60/240
cards, versus Cantrip's 16.921/19.844 million: 1.281×/1.156×. Within-process
variation is about 0.1% in batched runs. The observed cycle ratios remain
2.070×/1.863× under load; these are not clean throughput measurements.
At 960 cards Search uses fewer instructions but more cycles. Instruction count
is a work metric, not the parity criterion; investigate allocation, copying,
memory behavior and instruction cost alongside reductions in work.

Separate memo diagnostics find a 95.87% hit rate, 301 inherited layers and
898 inherited hits per game, with identical counts at 60/240/960 cards. Avoid
assuming frequent cache misses explain the gap. Memo inheritance and copying
remain targets, while these counts do not explain unused-library scaling.
The diagnostic adds no ordinary cache, rule, wire or rollback changes.

Main `2c964f26c2` is integrated at `fb1632a494`. The
[combat repair and hot-path follow-up](../tools/engine-comparison/RESULTS.md#combat-repair-and-hot-path-follow-up)
retain attack participation through removal, skip the required empty-combat
steps, and align both timed games at first main. All 152 scripted priority-pass
boundaries now match. The corrected baseline and conditional observer,
characteristic and cursor-memo shortcuts retain all 836 command-boundary
state/event fingerprint pairs. Codec/hash and recipient versions advance
together, with older checkpoints retaining their pinned runtime.

The preceding retained [characteristic ID-list change](../tools/engine-comparison/RESULTS.md#inline-characteristic-id-lists)
uses existing two-ID inline storage with unbounded spill, preserving ordered
duplicates, canonical/wire sequences and rollback policy. It removes 370 Search
and 972 Production allocations per game at both deck sizes. Headers remain
24 bytes. Eight 512-game memory runs are stable; held heap falls slightly,
while the Search 20-game batch peak rises 176 bytes. All 112 targeted tests,
836 fingerprints and lint/format gates pass. No codec numbers changed.

CPU improvement is still unverified: the first paired attempt throttled, and
the repeat refused to start after 31 thermal checks. A third attempt also
throttles at both deck sizes; all pairs remain in the evidence. Continue work
with instruction counts and reserve clean timing for throughput validation. Retain
the allocation reduction without claiming a throughput gain. The last clean
2.03×/1.84× comparison below applies to the preceding `c53d5d84e1` runtime.
CPU parity remains open; staging work and characteristic-cache maintenance
remain larger measured targets than IR execution or residual SHA.

The preceding [characteristic cache-reuse trial](../tools/engine-comparison/RESULTS.md#shared-unmodified-characteristics-trial-rejected)
was rejected and restored the runtime to `c53d5d84e1`. Reusing a cached
intermediate result under the existing absence proof saves no allocations in
the benchmark. Search paired CPU speedups are only 1.009×/1.018×, with five of
nine and four of seven pairs faster. All 41 targeted tests, 836 fingerprints
and lint/format gates pass. No codec numbers changed; main is already included.

The last clean pre-ID-list CPU medians are 6.205/6.744 ms versus Cantrip's
3.052/3.674 ms, or **2.03×/1.84×**. All recorded timing speed limits are 100%,
and neither engine uses PGO or LTO. This measures the same retained runtime,
not a further optimization; CPU parity remains open. Cantrip caches printed
characteristics and copies a fixed-layout value. Inline ability and keyword
lists are now implemented above; shared immutable printed values remain a
separate, unimplemented design lead.

The earlier [per-engine event-buffer trial](../tools/engine-comparison/RESULTS.md#search-event-buffer-trial-rejected)
was also rejected. Reusing empty
Search staging capacity saves 261 allocations and 392,832 requested bytes per
game, but paired Search CPU speedups are only 0.996×/1.002× at 60/240 cards.
Production is slower at 60 cards. The candidate adds up to 15,872 empty-buffer
bytes per retained engine, and the 20-game batch's peak rises 110,112 bytes.
All 836 fingerprints, 34 candidate tests and lint/format gates pass; eight
512-game memory runs are stable. No codec changes were made.

That session measured the retained baseline at 1.99×/1.87× Cantrip CPU time.
The per-thread empty buffer above avoids that per-position cost and measures
instruction savings. Execution-rooted profiles still place most work in staging and
transactions. They also show residual in-flight action SHA, about 1.72% of
sampled cycles: optional committed-state hashing does not disable local
continuation-fence hashes.

The retained [zone-membership change](../tools/engine-comparison/RESULTS.md#zone-membership-copies)
borrows lists for read-only position checks and avoids rebuilding the planner's
ordered membership map. All validation and simultaneous placement semantics
remain intact. Three runtime functions change without codec or state-layout
changes. It saves 144 allocations/game and 40,464/63,504 requested bytes at
60/240 cards. All 836 fingerprints, 51 focused tests, formatting and
workspace/harness Clippy pass.

Search paired CPU speedups are 1.058×/1.043×; the unchanged Cantrip controls
are 1.005×/1.040×. The 60-card result favors the change, but the 240-card gain
tracks the control and does not establish an independent improvement.
Production paired medians are approximately flat. All timing speed limits are
100%, and neither engine uses PGO or LTO. Retain the simpler code and verified
allocation reduction. That session's Search CPU medians are 6.248/6.262 ms versus
Cantrip's 2.946/3.666 ms, or **2.12×/1.71×**; parity remains open. These fresh
absolute ratios must not be used as a speedup estimate against another session.

The preceding [replacement planning guards](../tools/engine-comparison/RESULTS.md#replacement-planning-absence-guards)
skip life replacement without an active-game gain, and discard planning without
an effect discard or random instruction. Foreign cursors and unused placement
answers or witnesses still fail. Applicable replacement behavior, event order
and rollback remain intact. The change saves about 217 allocations and 60 KB
of requested bytes per game, or 2.6% of Search allocation calls. The fresh
allocation-stack capture attributes the savings to the intended planners.
All 836 fingerprints and 37 focused native tests pass, along with formatting
and workspace/harness Clippy.

Alternating ordinary-release comparisons observe Search CPU speedups of
1.071×/1.076× at 60/240 cards, with 14 of 16 pairs faster. Production is
approximately flat; all recorded CPU speed limits are 100%. Neither engine uses
PGO or LTO. Individual samples and the unchanged Cantrip control still vary,
limiting the precision of the CPU gain. Those retained Search measurements
are 6.368/6.964 ms per game versus Cantrip's 3.070/3.870 ms, or
**2.07×/1.80×**. Retain the guards; CPU parity remains open. Repeated transaction
and event-staging work remains the larger measured target.

A subsequent [lazy memo-table storage trial](../tools/engine-comparison/RESULTS.md#lazy-memo-tables-trial-rejected)
is rejected and both Rust files are restored exactly to `9680676f57`. Search
paired CPU speedups are 0.951×/1.048×: the 60-card run records minor throttling,
and the 240-card gain matches the unchanged Cantrip control. Warmed allocations
are identical; the fresh-game trace adds 49 calls and 9,408 requested bytes.
All 42 candidate regressions and 836 fingerprints pass. A candidate-only
2,048-game memory check is stable between games 256 and 512, but does not prove
a memory reduction. Fresh hardware-cycle attribution still places memo
inheritance near 4% of execution; layout changes have not established a CPU
gain. The event reducer's largest branches are zone-batch application and card
draws. The membership-copy change above removes two costs from this area;
reference maintenance and repeated boundary staging remain candidates.

The preceding [step-trigger collection change](../tools/engine-comparison/RESULTS.md#step-trigger-allocation-reduction)
streams existing zone members and filters abilities before sorting. It saves
1,329 allocations and 45,912 requested bytes per game in both modes and deck
sizes, about 13.7% of Search calls. Its 836 fingerprints and 40 focused native
regressions pass. An earlier [in-place memo storage trial](../tools/engine-comparison/RESULTS.md#in-place-memo-storage-trial-rejected)
was rejected after mixed Search CPU results, slower Production medians and
unchanged allocations. Neither memo-slot layout trial establishes a CPU gain.

The investigation below predates those repairs.

The [call-stack investigation](../tools/engine-comparison/RESULTS.md#call-stack-comparison)
records 314,298 hardware cycle-weighted samples across both engines. It also
finds a rules-trace mismatch: Vizier executes blockers and damage steps in seven
combats with no attackers. Repair that progression and align the initial
boundary before interpreting the raw-game ratio as equivalent legal work.
Those extra steps account for about 5.5–5.7% of diagnostic command time under
throttling; this is not a measured net speedup. The main remaining leads are
repeated event staging, observer setup and characteristic-memo work: 225
boundary transactions and 1,784 memo epoch renewals per fixture game.
No engine change is made in this investigation. The final timing attempts
throttle and do not replace the retained reference below.

The latest complete reference for retained runtime `d08e8a0028` measures
Search at 6.878/6.940 ms per game versus Cantrip at 2.999/3.681 ms with
60/240-card decks: 2.29×/1.89× the CPU time. All recorded CPU speed limits are
100%. A subsequent boxed-plan ownership trial (`c6d4a38481`) saves 114
allocations and 38,304 requested bytes per game but does not establish a
consistent CPU improvement: 240-card Search and both Production paired
medians are slower. It is reverted in `48601ffba0`; exact crate-tree and
benchmark-input equality restore the validated retained runtime. The trial's
69 focused tests, 976 fingerprint pairs and lint/format gates passed, and all
timing evidence remains in the
[report](../tools/engine-comparison/RESULTS.md#boxed-plan-ownership-trial-rejected).
CPU parity remains open.

Runtime `d08e8a0028` recycles small characteristic-memo tables on epoch
eviction. All old answers and parent/depth metadata are cleared, while FIFO
order and invalidation remain unchanged. Tables with capacity above 16 are
released on eviction. Warmed Search saves 593 allocation calls and 111,344
requested bytes per game; Production saves 589 calls and 110,224 bytes. Both
original CPU comparisons throttle, so their paired Search medians of 1.013×/1.033× do not
establish a speedup. A separate retained-memory diagnostic checks 12,288 native
games across 24 fresh processes. Both modes and deck sizes retain another
269,356 requested heap bytes per thread after 256 games, with identical repeats.
Extended Search/60-card and Production/240-card runs keep exactly that delta
through 1,024 games; total live heap is stable from game 256. Keep the allocation
reduction with this measured memory cost. These are thread-local requested-byte
counts, not RSS or a universal cache-size bound. All 152 focused tests, 976
fingerprints, Clippy and formatting pass; the new diagnostic also passes its
Clippy/format gates.
The [current report](../tools/engine-comparison/RESULTS.md#kept-runtime-and-remaining-gap)
retains the timing conditions and distinguishes warmed allocation counts from
the fresh one-game profile. CPU parity remains open.

Runtime `74693fcc70` reuses owned event buffers while retaining ordinary
rollback and exact event provenance. Both modes and deck sizes save 108
allocation calls and 126,480 requested bytes per game. The earlier complete
60/240-card comparison for that revision reports Search at 2.34×/1.98× Cantrip
CPU time, with CPU speed limits at 100%. Its paired Search medians are
0.977×/0.998×. A separate
15-pair 60-card repeat is flat at 1.000×, so the initial slowdown does not
reproduce and no CPU gain is claimed. Keep the allocation reduction; parity
remains open. All 161 focused tests, 976 state/event fingerprint pairs, Clippy
and formatting checks pass. Its allocation trace identified repeated small
characteristic-memo table allocations, motivating the reuse change above.
See the
[current measurements](../tools/engine-comparison/RESULTS.md#kept-runtime-and-remaining-gap).

Earlier measurements follow.

The [state representation comparison](../tools/engine-comparison/STATE-MEMORY.md)
identified 792-byte object rows versus Cantrip's 480 bytes. Moving stack-only
payloads behind owned boxes reduces our row to 312 bytes and measured position
memory to slightly below Cantrip's at both deck sizes. Sharing turn-history maps
then saves 6.3% of Search allocations and 11.4% of Production allocations.
The earlier comparison without reported throttling puts Search at 2.23×/1.97×
Cantrip's CPU time at 60/240 cards. Smaller event records, inline type lists and
direct payment matching reduce allocation traffic. Runtime `678e5ac35e`
also narrows two turn-boundary designation scans. Their traversal reduction is
verified, but both CPU comparisons throttled and cannot establish a new speedup
or gap. Runtime `f67852ca8f` borrows unchanged payment timing choices,
saving another 112 allocation calls and 2,912 requested bytes per game in both
modes. Its paired Search CPU medians improve 1.5%/1.7%, with substantial sample
variation. Runtime `c9dbec7743` keeps turn-boundary occurrences inline,
saving a further 296 allocations and 71,040 requested bytes per game in both
modes. Its CPU benefit remains unproven: the 60-card Cantrip control shifts
similarly, and the 240-card comparison throttles. Runtime `a72d4c32ff`
reuses shared characteristic results in five read-only queries and borrows the
departure object during zone transitions. It retains the mutable history-record
copy for reference rebinding. Both modes and deck sizes save another 96
allocations and 7,432 requested bytes per game, with unchanged peak extra live
heap bytes. Both timing comparisons throttle, so no CPU gain or reduced gap is
claimed. All 116 focused tests and 976 state/event fingerprints pass. Frequent
small allocations and event staging remain measured targets; CPU parity remains
open. See the
[latest validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-thirty-validation/verification.json).

The [matched game benchmark](../tools/engine-comparison/RESULTS.md) found that
full state hashing consumed 63.55% of sampled production CPU. Search avoided
that cost but still paid for allocations, characteristic derivation and scans
for mechanics absent from the game. The existing undo experiment saved memory
but gave only a modest improvement when exploring new branches; it remains
opt-in rather than becoming the production search implementation.

## Changes

- Reuse the existing incremental Merkle implementation when acknowledging a
  committed command. The complete event batch identifies dirty sections.
  Unchanged sections retain their hashes. Fixed-size tree and scratch arrays
  replace heap allocation for Merkle bookkeeping.
- Index cast-method markers by each game's object-store mutation version.
  Suspend and Bestow queries reuse that index until an object changes.
  Mutable access, insertion, removal and undo invalidate it. Results retain
  canonical object order and the existing active/inactive game semantics.
- Allocate characteristic memo epochs only when there is a value to remember
  or a populated ancestor to inherit.
- Borrow the engine for combat damage calculation until a face-down combatant
  actually needs revealing; apply reveals to a lazily created clone.

## Hash invariants

The committed hash cache belongs to the engine, is shared immutably by forks,
and is excluded from serialized records. It is reused only when its revision
matches the next batch's base revision and its initial-root identity still
matches the engine. Before staging, a changed mutation epoch also invalidates
it. Checked execution additionally compares the prior cached root with the
current full state, supporting internal fixtures that edit topology directly.
Replacing a setup root therefore invalidates it even if that root retained the
same revision. Search clears it and publishes its
existing zero hash. Restore, editor rebasing and semantic setup start with no
cache; unmatched revisions rebuild from the full state.

Checked execution compares every incremental commit hash with the full
canonical encoding. Benchmark preparation independently checks every published
production root outside timing. Continuation fences still use full hashing;
the cache does not weaken their state-integrity check. The hash profile, event
chain and wire format are unchanged.

This is section-level reuse. A change to an object still rehashes the object
section; per-object Merkle leaves would require a separate design and hash
profile decision. No hash algorithm or validation has been disabled.

## Validation and measurements

Validation:

- 2,033 distinct MTG tests passed across the full run and a targeted rerun
  after correcting the new fixture's battlefield lookup; one test is ignored.
- The full run reported 2,032 passes and two failures. The corrected fixture
  passes separately; the other failure is the baseline issue below.
- Workspace and standalone benchmark all-target Clippy passed with warnings
  denied, including the experimental search-journal feature.
- Workspace formatting checks passed.
- Both deck sizes passed the release harness's complete-game, full-hash,
  rollback and redo checks outside timing.

The [matched benchmark report](../tools/engine-comparison/RESULTS.md#optimized-live-engine)
records production improving from 67.291 to 39.644 ms/game with 60-card decks
(1.70× throughput), and from 157.431 to 76.105 ms with 240-card decks (2.07×).
Production allocated bytes fall 31.3% and 23.5%; search bytes fall 10.0% and
22.4%. Search timings are mixed: 14.078 versus 12.831 ms at 60 cards, and
22.045 versus 24.125 ms at 240. The unchanged Cantrip control was 6–9% slower
in the new runs, so no consistent search runtime gain is claimed.

The search-key test
`game::analysis::simulation_tests::keys::a_root_binding_to_an_object_made_anew_is_another_position`
also fails on the clean baseline `186c42d775`, with identical hash values.
[Baseline reproduction](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/validation/baseline-key-failure.txt)
is retained; this unrelated rules-key behavior is unchanged by the optimizations.

## Search cache reuse

Cursor-only events now retain the derived-answer epoch rather than creating
another memo layer. The separate mutation epoch still advances on every event
and transaction commit. Full-state hash caches continue to use that mutation
epoch. A scratch epoch isolates queries during event application, and object
or board changes retain the existing invalidation rules. Forks share valid
answers until their rule inputs diverge; rollback still invalidates derivations.

Payment queries use the derived epoch for board answers. Mana-unit and pool
results include event provenance, so they use a separate bounded cache keyed
by the mutation epoch. This distinction avoids reusing a mana result with the
wrong event cursor. Checked execution still recomputes characteristic hits.

The follow-up benchmark alternates preserved binaries of the preceding commit
and this change in the same session. See the
[benchmark report](../tools/engine-comparison/RESULTS.md) for timings and retained
raw results. This measures the same nine-turn scenario, not arbitrary decks or
a complete bot's action enumeration and tree policy.

## Compiling effect programs

The follow-up search profile attributes 0.85% of samples to creating/resuming
`EvaluationContinuation`. It attributes 17.06% to characteristic derivation and
29.40% to allocator stacks; inclusive categories overlap. The broad spell
resolution stack also contains transactions, observations and state-based work,
so its total is not interpreter dispatch overhead.

Source cards already lower to typed IR before play. This scenario does not
justify a native-code compiler: even removing the entire sampled evaluator
would save less than 1% here. Complex effect-heavy scenarios may differ and
need a separate profile. Any future specialization must preserve semantic work
prices, resumable continuations, typed proposals and the shared reducer.

## Optional hashing and replay recording

The existing `ExecutionMode::Search` already runs the shared rules engine
without canonical commit hashes, event-chain hashing, or full-state hashes in
in-flight fences. The hypothesis runner discards committed batches after each
step and releases command receipts when their suspended action is finished.
Rule history needed by cards remains in `MagicState`. Search keys may still
hash a position when the search explicitly requests one. Suspended-action
records still maintain their own resume digest; a later cycle profile attributes
about 1.1% of Search samples to this hashing. Search is not entirely SHA-free.

Search also skips rollback inverses: a failed search engine is discarded.
Rollback is needed only if the runner must recover and continue after a command
fails partway through its mutations. A local bot match that aborts the game and
discards the engine on any rejected or faulted command may omit rollback too.
Match lifetime does not decide this policy. Ordinary suspensions and work yields
are resumable progress, not failures. An unrecorded runner that needs recovery
should retain transaction rollback while omitting hashes and durable history.

`set_execution_mode(ExecutionMode::Search)` selects the disposable profile.
Journal retention is currently caller-managed: the complete-state hypothesis
runner handles it, while the benchmark's trimming API is feature-gated.
This change does not claim a stable unrecorded-match host API or an external
recorder implementation.

A future boundary refactor should separate four policies now mixed into the
engine profile: integrity hashing, retained replay/receipts, disposable versus
rollback-capable transactions, and diagnostic checking. An optional host-owned
recorder can consume completed batches and maintain durable replay material and
canonical checkpoints. The unrecorded
runner should own the engine and automatically release completed batches and
receipts, retaining an active continuation's owner until it finishes. Its
results must identify missing hashes explicitly and must not be admitted as
production replay evidence.

Transient events, RNG, rules history, decision ownership and deterministic work
accounting remain core execution concerns even when no replay is saved.
Transactional rollback is an independent recovery policy. Removing durable
recording does not require a second rules implementation or native card code.
The present optimization preserves production hashing and replay contracts.

## Follow-up validation and results

Follow-up validation: 27 distinct memo, payment and simulation tests passed
across the initial run and one corrected-fixture rerun. Workspace all-target
Clippy passed with warnings denied, and formatting passed. Both deck sizes
passed the release harness's game/hash/traversal checks. The full MTG suite was
not repeated for this follow-up; the targeted tests include fresh-derivation
checks across search forks. [Evidence](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/search-cache-validation/verification.json).

The 60-card game improves from 12.683 to 12.073 ms in median raw search
execution, with 1.045× median paired throughput and improvements in eight of
nine pairs. The 240-card result is inconclusive: raw medians are 21.451 and
21.711 ms, while the median paired ratio is 1.013×. Fresh branch traversal does
not show a consistent improvement. Allocations fall by 1,155 calls and 0.184 MiB
per game at either size. These measurements support a modest forward-execution
improvement, not a general tree-search speedup.

## Cantrip parity work

The next pass targets ordinary rule queries and allocation traffic. The matched
60-card game is still about four times slower in Search, and the 240-card game
about 5.6 times slower, in the preceding paired run. Parity remains an active
goal; production and search must be reported separately.

Static-source construction now reuses classifications of identical printed
inputs within one immutable index build. The key includes card, face, role and
zone. Copy values, face-down objects, tokens and mutated composites use the
existing full classification. Checked mode recomputes reused answers. This
cache has no cross-state lifetime and changes no source invalidation rules.

The object marker index also identifies token candidates, Prepared copies and
face-down rules,
retaining canonical object order and mutation-version invalidation. Read-only
trigger and activation queries share characteristic values. Printed ability
ordinals avoid general multiset allocation when a small intrinsic list already
has unique ordinals; grants and collisions retain the general assignment.
The chosen-color mana decoder reuses its six exact immutable IR patterns.
Reveal planning preserves its input event buffer when no object uses the
applicable face-down rule.

Zone-trigger observations are built only after finding a catalog or delayed
trigger consumer. Haunt cleanup still runs before that check. The boundary
choice pass returns its already derived simultaneous state-based batch rather
than discarding it and repeating preparation and derivation. All execution
profiles continue to use the same rule evaluator, reducer and boundary driver.

Rollback, production hashes, replay material and deterministic work prices are
unchanged. The first pass passed 2,037 MTG tests, with the known baseline failure
excluded. Subsequent focused runs passed 49 boundary, 17 face-down, one content,
255 simulation/turn/storage and 23 entity-storage tests. Workspace all-target
Clippy and formatting passed. The release harness validates full games, hashes
and traversal at both deck sizes outside timing.

Allocation tracing identified repeated cleanup previews at the turn boundary.
The skip-turn offer now passes its prepared advance to untap planning instead
of discarding it and preparing the same state again. Resumed choices still
reconstruct and validate their answers against the current state. No prepared
state survives a command boundary. Search history trimming also removes a sole
completed receipt with `BTreeMap::pop_first`, which retains the empty root on
the measured Rust toolchain; active continuations retain their receipts.

Game-owned object, effect and relation payloads now use dense chunks of 16
entries shared by state forks. A write copies only a shared chunk, and a swap
removal copies at most the affected and final chunks. The game directory and
canonical iteration order remain unchanged. Chunk layout and ownership are
runtime details excluded from snapshots, equality and hashes. Tests compare
cross-chunk removal/regrowth with a dense vector and count payload clones to
verify fork isolation and bounded copying.

Paired runs against `7c59cdc866` measure this pass through `2185308514`. Search
improves 1.32× at 60 cards and 1.70× at 240; fresh clone-and-execute traversal
improves 1.54× and 2.21×. Search allocations fall from 47,246 to 20,528 calls per
60-card game, and from 100,526 to 20,572 at 240. Search remains about 3.0–3.3×
slower than Cantrip. Production improves 1.12× and 1.15× while retaining hashes
and recovery. These results do not establish parity.

Hardware cycle sampling under load attributes 19.15% of Search cycles to
allocator stacks, 8.30% to characteristic memo machinery and 1.20% to effect
evaluation. Inclusive categories overlap. Thread CPU clocks now complement
wall time in the harness, excluding scheduler waits while retaining cache and
frequency effects. Allocation instrumentation remains separate from throughput
measurement. See the [report](../tools/engine-comparison/RESULTS.md) for raw pairs,
sanitized cycle exports, validation logs and measurement limits.

The next pass retains the newest characteristic memo outside the epoch hash
map while preserving the same 256-epoch eviction and ancestor rules. Results
before static effects now share immutable characteristic records too; trigger,
text and mana readers request shared records and copy only fields they retain.
The verification guard still compares cache hits with fresh derivation.

Object stores retain the last eight changed identities. Marker indexes can
update those entries instead of scanning every object after each write. An
older index falls back to a complete scan. Insertions, removals, mutable access
and rollback use the same change log; Checked execution compares the entire
result with a fresh index. The log and cached indexes remain runtime-only and
fork independently. Paired thread CPU measurements improve Search 1.067× at
60 cards and 1.068× at 240. The unchanged 240-card Cantrip control improves
1.098×, so that run does not establish a narrower relative gap. Search still
takes about 2.8–3.0× Cantrip's CPU time. Allocations fall by 3,332 calls per
60-card game. MTG Clippy and 135 targeted tests passed; a new eviction test's
expectation was corrected and passes in the subsequent run. The release harness
passes at both sizes. See the report for raw pairs and cycle/allocation traces.

The next pass separates disposable mutation counting from undo storage.
Search previously pushed empty inverses and still allocated a commit-cursor
inverse. Its bounded journal now counts mutations without a vector or inverse
closures. A failed disposable state must still be discarded. Production and
Checked use the existing recoverable journal, and experimental make/unmake
retains that journal even under Search. The same reducer and event cursor
checks serve both paths. Event staging also transfers the first completed
batch's buffer instead of allocating another buffer and copying its events.
The core suite passes 33 tests, including disposable failure/budget checks.
The targeted MTG run passes 44 tests covering event budgets, rollback, boundary
work, execution modes, child-game recovery and the corrected memo fixture.
The interrupted child-game return test passes separately. Workspace all-target
Clippy and formatting pass. Both release comparisons pass game/hash/traversal
validation. Search saves 841 allocation calls and 720,224 requested bytes per
60-card game. Timing remains inconclusive: the paired CPU ratios are 1.020× at
60 cards and 0.991× at 240, with substantial control drift and a reduced CPU
speed limit observed after the 60-card run. Parity is not established.

The next pass targets zone transitions that previously took mutable access to
every object while rebinding designations and information references. Marker
indexes now identify objects that can hold those fields, keeping unrelated
payload chunks shared. Candidate order remains canonical across games. Checked
execution applies the reference reducer to excluded rows and asserts that they
would remain unchanged; ordinary index verification also compares with a full
scan. Entry-counter queries borrow catalog ability IDs instead of building two
temporary vectors. Workspace all-target Clippy, formatting and three focused
index tests pass. The full MTG suite passes 2,046 tests, with one ignored and the
previously reproduced baseline key failure filtered. The release harness's
game/hash/traversal validation passes at 60 cards. Production requested bytes
fall from 12,554,398 to 9,539,686 per game (24.0%); clone/make and make/unmake
bytes fall about 20–24%. Search saves only 33 calls and 67,000 bytes at 60 cards.
At 240 cards Production requested bytes fall 53.6%. Paired Search CPU ratios are
1.352× and 0.745× at 60 and 240 cards, while the unchanged Cantrip control moves
1.277× and 0.724×. CPU speed limits range from 42–57%; timing is inconclusive.


The following pass uses a borrowed ability slice when static-source membership
only needs a plain printed card's ability IDs. It shares catalog validation and
numeric evaluation with the owned copiable-value path, so malformed definitions
and missing chosen values still fail. Copies, face-down values, tokens and
mutated objects keep the existing full path. Memo verification compares the
borrowed result, including errors, with owned derivation. CardPack's internal
filters now iterate definitions without an intermediate vector; the public
vector-returning API remains available. Step-trigger discovery borrows catalog
IDs for zone cards, and static ability discovery for mana and casting permissions
uses the same validated view. Workspace all-target Clippy, formatting and 43
targeted tests pass, including missing-value/catalog errors, copy/face-down/
mutated ability ordering, granted triggers and static-source membership. The
60-card release harness passes full-game/hash/traversal checks. Search allocations
fall from 16,322 to 14,011 calls per game (14.2%), saving 23,888 requested bytes.
The 60-card paired CPU ratio is 1.063×, alongside 1.061× for the unchanged
Cantrip control. At 240 cards those ratios are 1.062× and 1.033×; variation still
prevents a reliable speedup claim. Production ratios are 0.947× and 0.981×.
Search still takes about 2.5–2.9× Cantrip's thread CPU time. All raw pairs and
before/after process load and power observations are retained in the report.


The next pass applies the game-owned designation index to boundary expiration.
It also includes objects designated by earlier planned changes, preserves the
full scan's object order and active-game scope, and uses the last planned
replacement before expiring records. Checked execution compares the complete
appended event sequence with a full scan. Borrowed records are copied only when
an expiration requires a replacement; the shared expiration helper visits each
predicate once and avoids building an unchanged replacement. The 196-test shared
engine suite, 53 targeted MTG tests, workspace all-target Clippy and formatting
pass. The release harness passes complete-game, canonical-hash and traversal
checks at both deck sizes. Search saves 28 allocations and 6,720 requested bytes
per game. Paired CPU ratios are 1.020× at 60 cards and 0.933× at 240, alongside
1.022× and 0.921× for the unchanged Cantrip control. There is no established CPU
improvement. After-change Search takes about 2.5–2.7× Cantrip's CPU time. The
state-memory diagnostic above identifies oversized common object rows as the
next larger representation target.


The next representation pass moves only spell and stack-ability payloads behind
owned boxes. Library cards and permanent rows no longer reserve the maximum
stack payload inline. Payload copies used temporarily by evaluation still clone
the value directly, avoiding a needless box allocation. The wire decoder boxes
the same decoded fields; enum variants, field encodings and canonical traversal
remain unchanged. Full before/after state and event-chain fingerprints were
compared at every command boundary in both execution modes and deck sizes:
all 976 pairs match. Workspace and harness all-target Clippy, formatting and
release game/hash/traversal checks pass. Three memory runs agree: 60-card opening
and terminal positions fall from 131,740 / 204,248 bytes to 70,300 / 121,208,
including rules-readable history. Search requests 20.8% fewer allocation bytes
per game, with 116 extra calls; Production requests 22.6% fewer bytes, with 319
extra calls. The MTG suite passes 2,050 tests, with one ignored and the previously
reproduced baseline key failure filtered; all 460 wire tests pass.

Paired Search CPU speedups are 1.047× at 60 cards and 0.967× at 240, alongside
1.039× and 0.970× for the unchanged Cantrip control. This does not establish a
consistent speed improvement. Search takes 8.112 / 9.354 ms versus Cantrip's
3.148 / 3.843 ms at the respective deck sizes: 2.4–2.6× slower. Memory parity
has not closed the execution gap. The new cycle breakdown separates the 45.8%
whole state-based transaction bucket from its 8.2% rule derivation: initial
event staging accounts for 32.0%, allocation for 19.3%, and characteristic memos
for 8.3%, inclusively and with overlap. The full allocation trace identifies
931 turn-history map copies and substantial temporary event-buffer growth.

The next pass shares the three per-player turn/upkeep timestamp maps with
`Arc`. Step changes and retained event snapshots no longer deep-copy unchanged
history. Actual turn/upkeep entry uses copy-on-write; editor construction and
recipient identity mapping build fresh maps. Hash and wire traversal still read
the same ordered entries, and wire decoding retains duplicate-player refusal.
The upkeep test now retains earlier snapshots across repeated and opposing
upkeeps to check their independent histories. The full allocation trace confirms
that timestamp-map clone allocations fall from 931 to 20. Search saves 889 calls
and 130,592 requested bytes per game; Production saves 2,999 calls and 455,504
bytes. Isolated position memory grows 72 bytes for shared-map headers, while an
additional fork retains 192 fewer heap bytes at the opening and 480 fewer at
the terminal position. Hash and event-chain fingerprints match at all 976
boundaries. The 217 focused MTG tests, 460 wire tests, nine compliance fixture
tests, workspace/harness all-target Clippy, formatting and release checks pass.

Longer paired batches still show substantial variation. Search CPU speedups
are 1.026× at 60 cards and 0.981× at 240, alongside 0.980× and 0.976× for the
unchanged Cantrip control. The small timing effect is not consistent across
deck sizes. Search takes 6.997 / 8.210 ms versus Cantrip's 2.958 / 3.538 ms:
2.3–2.4× slower. CPU speed limits are 100% throughout both comparisons, with no
owned compiler, test or profiler running during timing.

## Object and board cache lifetimes (rejected)

The next measured change gives isolated characteristic answers a separate
epoch. An environment-only change (life, mana, turn or combat state) renews
the board epoch and preserves the isolated epoch, avoiding inheritance layers
and copy-up allocations for unchanged objects. An object change inherits only
unaffected isolated answers; unrestricted changes expire both epochs. Cursor
changes preserve both, while the full-state mutation epoch still advances.

The journal captures both epochs before entering its scratch state, restoring
the permitted lifetimes only after successful event application or cursor
commit. Rollback keeps full invalidation. Lookup rejects board-dependent entries
when consulting an older isolated epoch, and payable-variable ranges continue
to use the board epoch. Fork, eviction, object-change and long-chain checks
remain, with an added stale-board-answer test and 300 environment-only changes
that preserve the original object answers. All 11 cache tests and 976 before/
after state/event-chain fingerprint pairs pass, as do lint, formatting and
release game/hash/traversal checks. Warmed runs save 573 allocations and 92,720
requested bytes per game at either deck size. The first-game trace shows
cache-related allocation calls falling from 831 to 264. The state header grows
16 bytes, and the warmed Search diagnostic's peak additional live memory rises;
fewer allocations do not establish lower peak cache memory. The full run passes
2,079 MTG tests (one ignored and the known baseline key failure filtered), all
460 wire tests and nine compliance fixture tests. Paired Search CPU speedups are
1.037× at 60 cards and 0.978× at 240, versus 1.006× and 1.021× for unchanged
Cantrip. This does not establish a consistent CPU gain; Search remains 2.3–2.4×
slower. This version's isolated lookup probes the fresh board epoch first, adding
an outer-table miss even when its valid object answer is held directly.

A separate matched build adds thin LTO to both engines without changing their
sources or other compiler settings. Search's paired CPU speedups are 1.091×
and 1.011×, alongside 0.981× and 1.034× for Cantrip. After-change Search remains
about 2.4× slower. The 240-card comparison has substantial variation and CPU
speed limits from 57–100%; every sample is retained. No owned compiler, test or
profiler runs during either comparison. The release profile remains unchanged.

A follow-up tries the directly held memo before the other valid epoch. Search's
paired CPU speedups are 1.031× and 0.974×, versus 1.018× and 1.005× for unchanged
Cantrip. CPU speed limits stay at 100% and no owned compiler, test or profiler
runs during these measurements. Allocation traffic is unchanged. Neither
lookup order establishes a consistent CPU benefit across deck sizes, so the
separate isolated epoch and its extra memory retention are removed. Further
work uses the previous single derived epoch and lazy inheritance. All results
remain in the [comparison ledger](../tools/engine-comparison/RESULTS.md).

The review also found that characteristic-cache validity was being used to skip
state-based checks. An isolated failed draw preserves characteristics but must
still cause the empty-library loss check. The journal now tracks state-based
input preservation independently, with an explicit conservative event whitelist.
The reduced regression fails before the fix and passes afterward, with exact
production rollback. Forty-four focused tests, workspace/harness Clippy and all
976 state/event-chain fingerprint pairs pass for the tested lookup experiment;
the restored-cache combination at `d22167111e` passes all 42 retained focused
tests, workspace/harness Clippy, formatting and all 976 fingerprint pairs.
Game/hash/traversal smoke checks pass at both deck sizes.
[Restored-baseline validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-fourteen-validation/verification.json).

## Borrow player ordering and defer pass-history copies

Priority planning counts participating seats through a borrowed iterator. It
materializes the accumulated pass list only for a handoff; resolving or
advancing a completed window does not copy a list that is immediately discarded.
Magic likewise copies its previous priority state only when emitting a handoff
event. The shared admission and completion rules remain common to both APIs.

Rules queries expose the surviving seat ring and APNAP order as iterators.
Consumers that only count, filter or rank players avoid an intermediate vector.
Legend decisions retain an owned order only when legend groups exist. Every
state-based, observer, replay and transactional rollback check still runs as
before. Runtime `9ae0338a43` passes 196 shared-engine and 92 targeted MTG
tests, both lint checks, formatting and all 976 fingerprint pairs.
The paired comparisons against `d22167111e` save 916 allocations and 10,064
requested bytes per game at both deck sizes in Search and Production. Search
CPU speedups are 1.005× and 1.000×, alongside 1.018× and 0.953× for unchanged
Cantrip; they do not establish a CPU gain. The mechanical allocation removal
remains, with no measured increase in peak additional live bytes. The remaining
Search gap is 2.59× at 60 cards and 2.35× at 240 in this session.
[Measurement and validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-fifteen-validation/verification.json).

## Event deadlines and cached rules inputs

A reduced event/derivation regression found that a priority event could expire
an `UntilEvent` continuous effect while retaining its cached characteristics:
the cached creature power stayed at 7, while a fresh derivation returned 6.
Cursor-only classification must account for the event clock as well as the
explicit mutation payload. This is an internal regression, not evidence that a
particular public card command had emitted this lifetime.

Before staging, the journal now checks whether advancing the event clock expires
a timed rules record. At a deadline it drops all characteristic entries,
including isolated object entries that can read their own designations, and
requires state-based actions. Object designation checks use the existing
incremental marker index without collecting another candidate vector. The
check adds no state field or epoch. Knowledge-grant deadlines remain a separate
observer/projection concern; this predicate does not authorize an observer
shortcut. Runtime `6a6c9e5b48` preserves all 976 state/event-chain fingerprint
pairs, passes workspace and harness Clippy, and leaves allocation traffic and
peak additional live bytes unchanged. Ninety-five distinct focused tests pass
across the original run and a corrected Painter's Servant designation fixture;
the original fixture failed before reaching its expiration assertion. The
subsequent query optimization includes the correction and passes 2,083 MTG
tests, with one ignored and the known baseline key failure filtered. Paired
Search CPU speedups are 1.011× and 1.006× at 60 and
240 cards, alongside 1.019× and 1.002× for unchanged Cantrip. This is a retained
correctness repair, without an established speed gain. Search remains 2.50× and
2.25× slower in this comparison.
[Evidence](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-sixteen-validation/verification.json).

## Reuse selected runtimes and narrow Role candidates

Runtime `392071a261` retains the selected `GameRuntime` in `FlowContext`, avoiding
repeated runtime selection while preserving directory generation, ownership and
stored-identity checks. Role and token-Aura state-based checks consider every
token and attachment source in the active game, sorted by identity. Attached
non-token copies remain candidates; Checked and MemoVerification compare the
result with the complete object scan.

All 976 state/event-chain fingerprint pairs match, and 110 focused tests and
2,083 full MTG tests pass at the test-helper correction `f30656c00d`. One test
is ignored and the known baseline key failure is filtered. Formatting and
workspace/harness Clippy pass. Wire and compliance validation are assigned to
the following incremental-index build; no result from that build is attributed
to this runtime. Paired Search CPU speedups are 0.985× at 60 cards and 1.067× at
240, with unchanged Cantrip controls of 0.972× and 1.016×. Allocations are
unchanged. There is no clear Search gain at 60 cards; the larger game improves
in six of seven pairs. All samples and control variation are retained.
[Validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-seventeen-validation/verification.json).

## Finding unnecessary traversal work

The [AST census](../tools/scan-census/src/main.rs) records iterator starts and
`for` inputs, their enclosing functions, source locations and syntactic nesting.
At `3e9c9da822`, it parses 2,555 files without errors and identifies 6,985
traversal sites not classified as tests. Of those, 342 cover objects, effects,
relations, records, regions or game instances, and 26 are syntactically nested.
These are review candidates, not diagnosed inefficiencies. The census is
untyped, does not expand macros or follow helper calls, and uses heuristic
test/reference labels. Required Checked and MemoVerification scans remain in
the inventory.
[Inventory and reviewed leads](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/scan-audit/summary.json).

The expanded census also flags copies, materialization, ordering, bulk mutation,
membership, and iterator consumers whose source is unresolved. Repeated
callbacks in operations such as `retain` and sorting count toward syntactic
nesting. It parses 2,560 files without errors and adds 10,249 non-test-labelled
call-site candidates in those categories. This broadens the review queue; it
does not diagnose 10,249 unnecessary traversals. Shared-pointer clones and
indexed membership are among the false positives, and one iterator chain can
contain several recorded operations. Macros, receiver types and indirect calls
remain unresolved. Four focused census tests and its all-target Clippy pass.
[Expanded inventory and validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/scan-audit-expanded/summary.json).

Running the same census with `crates` as its root covers all 7,461 discovered
Rust files without parse errors, including runtime modules outside the original
four roots. It records 39,556 call sites not classified as tests, including cold
compiler and frontend work. The per-crate breakdown describes coverage rather
than runtime priority; profiling and execution-condition review still decide
which sites warrant measurement.
[Workspace inventory](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/scan-audit-expanded/workspace-summary.json).

The scan diagnostic exposes existing rules-work counters over the same complete
Search transcript, grouped by command and submission. Counts and scaling locate
work; they do not establish its CPU cost. Instrumented elapsed time must not be
substituted for the uninstrumented paired comparison. Expand coverage with
per-site invocation, row-visit and candidate counts where a reviewed site lacks
counters. Sampling profiles also cover expensive work hidden from the census.

The cycle summarizer's repeatable `--under` option partitions sampled work by
immediate child beneath a selected caller. On the kept runtime, the controller
watch wrapper contains 15.38% of all sampled cycles, but the watcher snapshot
itself accounts for only 0.30%; event staging accounts for 11.29% beneath that
wrapper. Initial and boundary staging also nest heavily. Broad wrapper names
are therefore insufficient evidence of scan cost. Memo insertion's sampled
children include 1.69% in memo destruction and 0.29% in named `memmove` calls,
making allocation lifetimes another lead. Inlining can hide additional copying.
These figures come from the existing under-load profile, not new timing; child
weights partition each caller but different caller groups overlap.
[Branch attribution and reproduction](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-search-cycles/stage-breakdown-metadata.json).

The first scaling diagnostic finds 36 static-source index rebuilds per game,
visiting 4,320, 17,280 and 69,120 object rows at 60, 240 and 960 cards per player.
The played game stays at 243 commands and every other recorded work counter
stays fixed. Three measured games after a warmup validate their exact final
states at each size. Incremental candidate maintenance is therefore a measured
lead. Runtime `abcc913eaa` now refreshes sorted candidate membership from the
owning object store's bounded mutation log, rebuilding if the retained interval
is incomplete. Ability-removal membership can remove its last source; stale
membership queries remain conservative. Rollback invalidation remains, as do
the active reference validation and an exact base-index comparison under
MemoVerification. The three measured games at each size now perform one full
build plus 106 incremental object visits across 61 refreshes. All other recorded
counter families remain unchanged. Search saves 136 allocation calls and 31,068
requested bytes per game; peak additional live bytes rise by 312 and 24 bytes
at 60 and 240 cards. Paired CPU speedups are 1.068× and 1.113×, against unchanged
Cantrip controls of 1.018× and 0.975×. Search still takes 2.30× and 1.92×
Cantrip's CPU time. No owned build, test or profiler overlaps the paired timing.

All 976 fingerprint pairs, 460 wire tests and nine compliance fixture tests
pass, as do formatting and
workspace/harness Clippy. The focused run passes 128 tests; one new scaling
fixture exceeds the authored puzzle limit before its assertion. The corrected
fixture passes, for 129 distinct focused checks. The preserved full MTG binary
passes 2,087 tests, with one ignored and the known baseline key failure filtered.
That result covers runtime `abcc913eaa` with the corrected fixture; it is not a
full-suite result for later changes. These counters do not cover every traversal
and their instrumented elapsed time is not reported.
[Count evidence](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/scan-audit/work-assessment.json).
[Incremental counts](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-scans/comparison.json),
[CPU comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-validation/cpu-assessment.json),
[validation scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-validation/verification.json).

Prioritize full index rebuilds, broad scans with narrow predicates, linear
lookups of known IDs, and repeated scans inside another traversal. Keep the
played game fixed while increasing unused libraries; separately vary battlefield
width, effects, attachments and inactive games. Compare candidate work and
uninstrumented CPU across these dimensions before choosing a representation or
index. A faster path must retain canonical ordering and compare against the full
reference under Checked or MemoVerification, including rollback and fork cases.

A fresh allocation trace of runtime `37155e612c` finds 635 allocations (10,160
requested bytes) in effective-ability ordinal discovery during one complete
Search game. Callers include single-ability lookups and filtering callers that
discard the temporary list. This is a measured allocation target even though
the collection is small. The trace also records 916 allocations in base
characteristic construction, 658 in payment allocation and 582 in characteristic
cloning. The first game has cold memo state, so its totals must not replace the
warmed allocation comparison.
[Allocation sites](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nineteen-allocation-sites/summary.json),
[capture scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nineteen-allocation-sites/scope.json).

The available macOS CPU Counters template was also attempted under build and
test load. Recording reached its 20-second limit but did not finalize within
60 seconds; exporting the incomplete trace failed. No instruction, cache-miss
or branch-miss counts are claimed from this attempt. The successful CPU Profiler
capture above supplies cycle attribution only.
[Counter attempt](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eighteen-hardware-counters/capture.json).

A five-second follow-up on the preserved `b5e5d8ca6e` profile binary completes
recording and TOC export successfully. The exported table inventory lists
time-profile/time-sample data but no separately named hardware-counter table.
No instruction, cache-miss, branch-miss or IPC result is accepted from it; this
resolves the earlier finalization failure without establishing usable counter
coverage. The raw trace stays outside version control, and the saved TOC omits
the captured process environment.
[Short capture and scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-hardware-counters/capture.json).

## Capture flow fields for rollback

Runtime `37155e612c` captures only the field written by each flow event instead
of cloning the complete flow, including unrelated combat, pending-trigger and
turn collections. Turn replacement still captures knowledge for Forecast
expiration; pending-trigger replacement still captures the allocation cursor.
Stack resolution saves the actual prior reference, including last-known
information, instead of reconstructing a live reference from the event's ID.
The reducer, event preconditions and transaction rollback contract are unchanged.

The new regression aborts every prefix of six different flow changes and checks
exact restoration of state and canonical hash in Checked and Production
transactions. Existing stack-retirement coverage now also rolls back the end of
resolution while its source is retained as last-known information. All 172
focused tests and 976 fingerprint pairs pass. Workspace and harness Clippy pass
after the test-only spelling correction in `d7b3552e94`.

At both deck sizes, Production saves 868 allocation calls and 207,892 requested
bytes per game, with 1,728 fewer peak additional live bytes in the warmed batch.
Fresh make/unmake and cached redo/undo each save about 3.53 allocations and 845
requested bytes per edge. Raw Search allocations are unchanged: disposable
Search skips most inverse preparation. Paired CPU speedups at 60/240 cards are
1.049×/1.105× for fresh make/unmake and 1.136×/1.100× for cached redo/undo,
against corresponding Cantrip controls of 0.999×/0.991× and 1.001×/1.013×.
Raw Search is effectively unchanged (1.007×/1.001×), and raw Production has no
established improvement (1.004×/0.965×, against raw controls of 1.046×/0.927×).
The older validation worker is suspended for measurement and resumed afterwards;
its sampled CPU time is unchanged throughout. All pairs are retained.
[Allocation comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nineteen-allocation-diagnostic/comparison.json),
[CPU comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nineteen-validation/cpu-assessment.json),
[validation scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-nineteen-validation/verification.json).

## Borrow effective ability definitions

Runtime `b5e5d8ca6e` returns a borrowed iterator for the existing short,
distinct-ordinal printed-ability case. Single mana-ability lookup can stop at
its match without allocating a temporary list. Grants and ordinal collisions
retain the general assignment algorithm; filtering still happens after identity
assignment. Callers that need a list preserve owned-vector reuse on that general
path. The initial iterator wrapper lost this reuse and regressed larger lists;
the ability-count diagnostic caught it before acceptance.

Both 60- and 240-card raw games save 635 allocation calls and 10,160 requested
bytes in Search and Production, with no change in peak additional live bytes.
Search calls fall to 11,523 and 11,521. Warmed hit/miss queries allocate nothing
at 1, 4 and 8 printed abilities; allocation metrics at 12 and 24 abilities match
the baseline after refinement. The final candidate passes 51 focused tests and
976 fingerprint pairs, formatting, and workspace/harness Clippy.

Paired CPU speedups are 1.005×/1.029× for Search and 0.984×/0.976× for
Production at 60/240 cards. Search improves in six of nine and five of seven
pairs. The unchanged-source Cantrip raw control is 0.930×/1.002×, including a
slower result in all nine 60-card after-binary samples. This materially limits
the 60-card interpretation. The measured post-change Search/Cantrip ratios are
2.06×/1.97×, not proof of equivalent Vizier improvement. Preserve the allocation
result, but resolve the Production tradeoff before claiming a broad CPU win.
All pairs are retained; CPU speed limits remain 100%, and the older validation
worker consumes no CPU while suspended for these measurements, then resumes.
[Final allocation evidence](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twenty-refined-allocation-diagnostic/comparison.json),
[CPU comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twenty-refined-validation/cpu-assessment.json),
[ability scaling](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twenty-refined-ability-allocations/comparison.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twenty-refined-validation/verification.json).

## Indexed memo storage (rejected)

Runtime `cc5572c706` moves older characteristic memos into a bounded ring and
maps epochs to slot indices. The directly held newest memo, 256-epoch FIFO,
inheritance, invalidation, flattening and independent verification are preserved.
The intent is to avoid moving 240-byte memo payloads inside the outer hash table.

Paired Search CPU speedups are 0.980× at 60 cards and 0.991× at 240 cards,
against unchanged-source Cantrip controls of 1.098× and 1.015×. Search is faster
in only three of nine and three of seven pairs. Production is 1.010×/0.985×.
The 60-card capture includes CPU speed limits of 75–100%; the 240-card run stays
at 100%. All samples remain in the evidence. This does not establish a Search
improvement, and warmed allocation calls, requested bytes and peak extra live
bytes are unchanged. The extra lookup indirection is not justified by these
results, so `cce74e0253` restores all engine sources exactly to `b5e5d8ca6e`.

All 976 state/event fingerprint pairs match. The new FIFO regression passes
through repeated slot reuse and retained/evicted fork revisits. Of the 243-test
broad selection, 149 tests complete before it is deliberately interrupted after
the CPU rejection; no completed broad pass is claimed. Release/allocation builds
and harness all-target Clippy pass. Workspace Clippy is not run for the discarded
candidate. The interrupted validation is retained separately from the successful
preflight and fingerprints.
[CPU assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-one-validation/cpu-assessment.json),
[validation and restoration](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-one-validation/verification.json).

## Smaller event replacement payloads

Runtime `6ecb9261d8` puts the replacement payloads of copy-state, stack-choice,
effect and execution changes behind owned boxes. Preconditions remain inline;
canonical and wire encoders still write the same values. Event kinds shrink
from 560 to 400 bytes and committed records from 656 to 496 bytes. The shared
game produces 580 events with none of these four variants, so its allocation
counts stay fixed while Search requests 419,680 fewer bytes/game and Production
605,280 fewer. Production peak extra live memory falls by 409,600 bytes. Games
using the boxed variants incur additional allocations when constructing or
cloning them; their CPU tradeoff remains outside this shared workload.

Search paired CPU speedups are 1.028× and 1.075×, with unchanged-source Cantrip
controls of 1.026× and 0.972×. Search is faster in six of nine and five of seven
pairs. The 60-card comparison tracks the control, while the 240-card result is
more encouraging. Production is 0.995×/0.992×. All samples are retained, CPU
speed limits remain 100%, and no owned build, test or profiler overlaps timing.
Absolute times from separate sessions do not establish a change's effect.

All 976 fingerprints and event frequencies match. The complete wire suite passes
460 tests, including 1,440 generated graph round trips. The focused MTG selection
passes 197 tests, including the affected performance-harness fixture, event
preconditions, copy/stack/effect mutations, subgames, independent roots and
rollback. Workspace/harness all-target Clippy and formatting pass. No fresh full
MTG-suite result is claimed. Search allocation traffic is now near Cantrip's,
but allocation calls remain about 2.4× its count; reducing those small allocations
is the next representation lead.
[Measured comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-two-validation/cpu-assessment.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-two-validation/verification.json).

## Inline type lists

The earlier allocation trace finds many four-byte allocations in characteristic
construction and cloning. An isolated `SmallVec<[u32; 2]>` probe keeps the same
24-byte native header as `Vec<u32>` and eliminates clone allocations for one or
two elements. Default spilled clones can request extra capacity. An explicit
clone path using an exact-length Vec above the inline capacity matches Vec's
allocation traffic at all tested larger lengths, through 1,025; no list is
truncated. The standalone probe established allocation behavior before runtime
integration; it did not measure engine CPU performance.
[Prototype, tradeoff and reproduction](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/type-list-prototype/README.md).

Runtime `ce70f5f114` now uses `TypeList<T>` for the three type families. Lists
retain order and duplicates, keep up to two IDs inline, and spill without a type
count limit. Larger clones allocate at occupied length. The actual-runtime
allocation diagnostic confirms the same 72-byte native `TypeLine` header,
zero clone allocations for lists of at most two IDs, and Vec-equivalent spill
traffic through 1,025 IDs. Measured enclosing state/event layouts are unchanged.

Against `6ecb9261d8`, Search saves 1,181 allocation calls and 4,724 requested
bytes/game at both sizes; Production saves 2,497 calls and 9,988 bytes. Search
calls fall to 10,342/10,340, still about 2.16 times Cantrip's 4,790. Search peak
extra live bytes rise by 68/524, while Production peak falls by 1,756 at both
sizes. Fewer allocation calls do not establish a smaller retained position.

Search paired CPU speedups are 1.003×/1.027× at 60/240 cards, with five of nine
and four of seven pairs faster. Cantrip controls are 0.992×/0.985×; Production
is 1.009×/1.007×. These mixed results support the allocation reduction, not a
broad CPU improvement. Post-change Search/Cantrip CPU ratios are 2.14×/2.02×.
All samples remain in the evidence; speed limits stay at 100%, and one-minute
loads range from 2.42–3.55 and 2.66–3.12. All owned builds, tests and profilers
are finished before timing.

All 976 fingerprints and committed event frequencies match. The complete content
library suite passes 154 tests, the focused compiler selection 67, the wire
library suite 460 (including 1,440 generated graph round trips), and the focused MTG selection
210. New storage and codec checks cover spilled lists, independent mutation,
ordering, duplicates, exact prior bytes and truncation refusal. Workspace and
harness all-target Clippy and formatting pass; no fresh full MTG suite is claimed.
[CPU and allocation comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-three-validation/cpu-assessment.json),
[actual type-list allocation checks](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-three-validation/type-list-allocation-assessment.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-three-validation/verification.json).

## Direct copy construction for type lists (rejected)

Runtime `80774e62e5` replaces iterator-based inline cloning with SmallVec's
`Copy` slice constructor. The values, exact-length spill behavior, native
layouts, and all measured allocation metrics remain unchanged. All 976
fingerprints match, as do the 13-row type-list allocation diagnostic and its
native header size. Three focused storage/codec tests, workspace/harness
all-target Clippy and formatting pass. Broader engine and wire suites are not
rerun for this refinement.

Search paired CPU speedups are 0.989×/0.975× at 60/240 cards, with four of nine
and three of seven pairs faster. Cantrip controls are 0.987×/1.022×. Production
improves to 1.055×/1.026×, but the 240-card Search regression moves against its
control and does not advance the parity target. All allocation calls, requested
bytes and peak extra live bytes are unchanged. `882d4859f6` restores engine,
manifest and harness sources exactly to `ce70f5f114`; preserved round23 binaries
remain the current baseline. All samples are retained, speed limits remain
100%, and no owned build, test or profiler overlaps timing.
[Comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-four-validation/cpu-assessment.json),
[validation and restoration](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-four-validation/verification.json).

A separate all-allocation trace of that rejected variant records 10,343 calls
and 2,456,738 requested bytes for one 60-card Search game. Its preparation differs
from the warmed benchmark by one call and 18,704 bytes; it is neither a timing
result nor a fresh retained-runtime profile. The largest named group is resource
matching (658 calls, 8,548 bytes). It allocates BFS scratch structures before
trying a direct match, making an equivalent direct-path check a concrete lead.
The transition reducer also clones an immutable departed-object snapshot used
only through references. Each change still needs its own measured comparison.
[Trace and scope](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-four-allocation-sites/scope.json),
[reviewed leads](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-four-allocation-sites/reviewed-leads.json).

## Direct and exhausted payment paths

Runtime `252af464e6` checks for the first directly available resource before
allocating the residual matcher's queue, parents, visited flags and path. This
preserves BFS's choice because it examines every edge of the initial requirement
before dequeuing a reassignment. An empty eligible list or exhausted pool cannot
have an augmenting path and returns immediately. Other inputs retain the
original unbounded BFS; they incur the new prechecks before that search.
Validation still precedes these paths, and payment application is unchanged.

An independent frozen copy of the previous matcher supplies exact paid/unpaid
plans for 297,984 small-input comparisons. Additional tests cover malformed
inputs, empty and covered costs, duplicate edges, quantity extremes and a 65-unit
reassignment chain. The full engine library suite passes 201 tests. All 976
release game fingerprints and event frequencies match; native layouts remain
unchanged. The separate 16-case allocation diagnostic covers resource pools
through 1,025 units and finds no increase in any recorded allocation metric.
Workspace/harness all-target Clippy and formatting pass. No fresh full MTG or
wire suite is claimed for this generic matcher change.

Both Search and Production save 312 allocation calls and 4,432 requested bytes
per game at 60 and 240 cards. Peak extra live bytes are unchanged; this is not
a retained-state size reduction. Search calls fall to 10,030/10,028, against
Cantrip's 4,790. Paired Search CPU speedups are 1.097×/1.012×, with six of nine
and four of seven pairs faster. Cantrip controls are 0.976×/0.972×; Production
is 1.020×/1.001×. Sample variation is substantial, so the larger gain is not a
general speedup claim. The change is kept for its measured allocation reduction
and positive paired Search results. Search still takes 2.30×/1.92× Cantrip's CPU
time in this session; parity remains open.

All owned builds, tests and profilers finish before timing. All samples remain
in the evidence; CPU speed limits stay at 100%, with one-minute loads of
3.19–4.83 and 2.40–3.08. Absolute times from separate sessions do not establish
a change's effect.
[Measured comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-five-validation/cpu-assessment.json),
[allocation diagnostic](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-five-validation/payment-allocation-assessment.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-five-validation/verification.json).

## Caller-attributed shared-state traversal

The `scan-profiling` feature in `dfa6e95f10` observes game-owned object/effect/relation
rows, match directories, explicit slot traversal, records and game instances.
Thin wrappers retain the caller location through generated adapters and deferred
game selection. Counters record invocations, actual row visits and whether an
iterator returned `None`. Length queries and unconsumed iterators do not visit
rows. Sessions are thread-local, with unique identities preventing an iterator
from leaking counts into a later or another thread's session. No profiling
state enters the match, hashes, events or snapshots. The module and caller
attributes are excluded from ordinary builds.

Directory rows exclude vacant arena slots; explicit slot traversal counts them.
Records and instances are counted before live filtering. These are not physical
cache-line touches or final predicate matches. Direct collection iteration,
copies, library internals and other uninstrumented access remain outside this
coverage. The CLI reports source/scope sites, command-kind totals and individual
submission totals. The summarizer verifies both aggregations before comparing
per-game averages across sizes.

The unchanged 243-command Search game observes 68 site/scope combinations and
8,018 invocations per game. At 60/240/960 cards, adapter visits are
5,865/15,945/56,265. Upkeep combat-history cleanup, intrinsic attack requirements
and next-turn phase-in handling each execute eight times, visiting
960/3,840/15,360 rows. Only unused libraries grow. Three initial marker/static
index passes and a colorless-damage-source lookup account for the other four
growing sites, each with one traversal per game. The older rules-work counters
show only initial static-source scanning growing, so adapter instrumentation
reveals previously uncounted repeated work.

The next optimization should narrow the two designation scans with the existing
game-local marker index, preserving exact event order and comparing against the
independent full traversals. Attack requirements need a complete permanent
candidate set that preserves controller, restriction and error behavior.
Measured traversal growth establishes leads, not CPU or allocation savings.
The 56 observed sites with zero visited rows still need mechanic-specific
workloads; effect, watcher, attachment and inactive-game scaling remain open.

Three measured games after a warmup pass exact final-state assertions at each
size. All 976 fingerprints match the `252af464e6` baseline with instrumentation
enabled and disabled. The focused suite passes 91 tests, including nine new
counter tests plus scoped storage, subgames and rollback checks. Default
workspace all-target Clippy, enabled-feature MTG test Clippy, harness all-target
Clippy and formatting pass. No new full MTG or wire suite, CPU speedup, or parity
claim is made for this diagnostic change.
[Assessment](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-six-scans/assessment.json),
[targets and correctness requirements](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-six-scans/reviewed-leads.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-six-validation/verification.json).

## Designation selection at turn boundaries

Runtime `678e5ac35e` selects upkeep-history and next-turn phase-in candidates
from the existing game-local designation index. Results retain object and
designation order, player predicates and phase-in behavior. Upkeep expiration
uses the existing lazy allocation helper. Checked execution compares exact
mutations with independently retained full scans. Ordinary rollback and the
hash/replay policies are unchanged.

The shared 243-command game saves 1,920/7,680/30,720 row visits at 60/240/960
cards per player. Each query still executes eight times; the dedicated
counters record no marked candidates in this particular game. All older
rules-work counters are unchanged. A separate fixture holds four candidates
constant as unused libraries grow through 0/32/240 cards; cold index builds
and change-log fallback remain outside that warm complexity assertion.

All 35 focused tests and 976 fingerprints in both feature configurations pass,
along with required Clippy and formatting checks. Two complete release
comparisons against `0a53bed5c8` retain all samples but report changing CPU
speed limits, down to 53% in the first and 55% in the repeat. The repeat began
after two 100% readings more than a minute apart. These measurements cannot
establish the optimization's CPU effect or a smaller Cantrip gap. Allocations
and peak extra live bytes are unchanged. Keep the narrower candidate selection;
its CPU benefit remains unproven. No new full MTG or wire-suite result is claimed.
[Counts](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-seven-scans/comparison.json),
[measurements](../tools/engine-comparison/RESULTS.md#narrower-upkeep-and-phase-in-selection),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-29/parity-twenty-seven-validation/verification.json).
