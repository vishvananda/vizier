# State representation and the remaining performance gap

Status: memory gap closed in this scenario; split-cache experiment removed

The split-cache experiment below was removed after mixed CPU results and higher
peak additional live bytes in the warmed Search diagnostic. Compact object
payloads and shared turn histories remain;
the shared-history section records their measured layout. CPU parity remains open.

## What still differs

Cantrip's state was materially smaller before the compact-payload change. The
measured `7eb06516c7` positions are slightly smaller in Vizier, including each
engine's rules-readable history. This comparison excludes undo capacity,
thread-local caches, the catalog and allocator overhead; it is not process RSS.

| Measurement at `7eb06516c7` | Vizier | Cantrip |
|---|---:|---:|
| Object row | 312 B | 480 B |
| 60-card opening position and rules history | 70,388 B | 71,856 B |
| 60-card terminal position and rules history | 121,296 B | 124,748 B |
| 240-card opening position and rules history | 244,852 B | 246,096 B |
| 240-card terminal position and rules history | 296,592 B | 298,988 B |
| Warmed allocation calls per 60-card raw game | 12,637 | 4,790 |
| Median thread CPU per 60-card raw game | 6.468 ms | 2.741 ms |

Size and access cost are different questions. Cantrip stores `Copy` object rows
in one vector, with small numeric fields and inline counters. Vizier stores
generational, game-owned objects in shared 16-row chunks, uses a directory for
lookup, and keeps nested collections and boxed stack payloads. Sharing reduces
fork copying, but adds indirection and ownership work. The current measurements
do not isolate how much of the CPU gap comes from that tradeoff.

The profile, collected under concurrent validation load, points more directly to
event staging, allocation and derived-query work. Initial staging accounts for
30.2% of sampled Search cycles, boundary
staging 25.0%, allocation 17.8%, characteristic derivation 9.7% and memo work
6.4%. These are overlapping categories. Effect evaluation is 1.2% and remaining
SHA work 1.3%, so eliminating either alone could not close a 2.3–2.4× gap.
Allocation counts identify extra work; they do not fully attribute the CPU gap.

The next useful experiments are to reduce temporary event-buffer traffic and
redundant queries while preserving the same reducer, event order and rollback,
then test smaller inline derived-value collections. Another reduction in total
position bytes is not, by itself, evidence of faster execution. Native IR code
generation is a lower-priority experiment for this workload.

Sources: [position measurements](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-memory/run-1.json),
[paired timing and allocation results](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-60-card/summary.json),
[cycle attribution](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-search-cycles/summary.json),
[Vizier object storage](../../crates/vizier-magic/src/state/game_entity_store.rs),
[shared payload chunks](../../crates/vizier-magic/src/state/game_entity_payloads.rs).
Cantrip's corresponding owners are `../cantrip-rs/crates/cantrip-state/src/state.rs`
and `object.rs` at the pinned comparison revision `0c86b29bb9`.

## Separate cache-lifetime result

Runtime `7eb06516c7` adds an isolated-characteristic epoch. Alignment increases
the `MagicState` header from 720 to 736 bytes; the 312-byte object rows and
additional-fork heap allocations are unchanged. Three identical runs measure
70,388 / 121,296 bytes for the opening / terminal 60-card positions, and
244,852 / 296,592 bytes at 240 cards, including rules-readable history.

Cache traffic falls, but the warmed two-game Search diagnostic's peak additional
live memory rises; this includes cache retention and is separate from isolated
position size. See the [allocation results](RESULTS.md#separate-object-and-board-cache-lifetimes).
Paired CPU timing still puts Search at 2.3–2.4× Cantrip's time; the cache change
does not establish a consistent CPU gain across deck sizes. A separate matched
thin-LTO experiment also leaves the relative gap near 2.4×.

Evidence: [memory results](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-memory/run-1.json),
[fingerprint comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-twelve-fingerprints/comparison.json).

## Shared turn-history result

Runtime `ff9e069e89` shares the three per-player turn/upkeep timestamp maps
across snapshots. The object row remains 312 bytes. `GameFlowState` shrinks
from 584 to 536 bytes, but isolated position memory grows **72 bytes** because
the maps now have shared allocation headers. The current totals, including
rules-readable history, are:

| Deck size per player | Position | Vizier | Cantrip |
|---|---|---:|---:|
| 60 | Opening | 70,372 B | 71,856 B |
| 60 | Terminal | 121,280 B | 124,748 B |
| 240 | Opening | 244,836 B | 246,096 B |
| 240 | Terminal | 296,576 B | 298,988 B |

An additional fork retains 192 fewer heap bytes at the opening and 480 fewer
at the terminal position. All three [memory runs](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-eleven-memory/run-1.json)
agree. Timestamp-map clone allocations fall from 931 to 20 in the full game;
Search saves 889 allocation calls and Production 2,999. All 976 state/event-chain
fingerprints remain identical. The [paired CPU comparison](RESULTS.md#shared-turn-histories)
still puts Search at 2.3–2.4× Cantrip's time; memory sharing has not closed that gap.

## Compact payload result

Runtime `920c394322` moves spell and stack-ability payloads behind owned boxes.
Object rows are now **312 bytes**, `ObjectRole` is 96 bytes, `MagicEventKind` is
560 bytes and `CommittedEvent` is 656 bytes. The methods and exclusions below
remain the same; all three new memory runs agree exactly.

| Deck size per player | Position | Before | After | Cantrip |
|---|---|---:|---:|---:|
| 60 | Opening | 128.65 KiB | 68.65 KiB | 70.17 KiB |
| 60 | Terminal | 199.46 KiB | 118.37 KiB | 121.82 KiB |
| 240 | Opening | 464.03 KiB | 239.03 KiB | 240.33 KiB |
| 240 | Terminal | 539.40 KiB | 289.55 KiB | 291.98 KiB |

This closes the measured position-memory gap in this scenario. It does not
establish CPU parity. Search now makes 14,099 allocations per 60-card game,
116 more than before, but requests 3,044,322 bytes instead of 3,842,538 (20.8%
less). Production makes 319 extra allocations and requests 22.6% fewer bytes.
At 240 cards the byte reductions are 20.0% and 19.9%, respectively. Timing
fields in these allocation-instrumented diagnostics are not speed evidence.

State and event-chain hashes match the previous runtime at all 976 boundaries
across Production/Search and both deck sizes. Workspace and harness all-target
Clippy, formatting, and full-game/hash/make-unmake checks pass. The MTG suite
passes 2,050 tests (one ignored and one previously reproduced baseline failure
filtered); all 460 wire tests pass.

The paired CPU comparison does not establish a consistent speed improvement.
Search's median paired speedup is 1.047× at 60 cards and 0.967× at 240, alongside
1.039× and 0.970× for unchanged Cantrip. Search still takes 8.112 ms versus
Cantrip's 3.148 ms at 60 cards and 9.354 ms versus 3.843 ms at 240: **2.4–2.6×
slower**. Memory parity has not produced CPU parity. The
[CPU report](RESULTS.md#compact-object-payloads) records all pairs and conditions.

Evidence: [memory results](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-memory/run-1.json),
[fingerprint comparison](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-fingerprints/comparison.json),
[60-card allocations](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-diagnostics/allocations-60.json),
[240-card allocations](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-diagnostics/allocations-240.json),
[allocation stacks](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-diagnostics/all-allocations.json),
[validation](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-validation/verification.json).

The new [Search cycle sample](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-search-cycles/summary.json)
was captured while the full test suite was running on two threads, as attribution
under load. It assigns 45.8% inclusively to state-based transaction work, 19.3%
to allocation, 9.6% to characteristic derivation and 8.3% to characteristic memos;
these categories overlap. Effect evaluation and SHA each account for about 1.3%.
The transaction bucket includes initial event staging and finalization: it is
not 45.8% spent checking state-based rules. The narrower rule-derivation stack
accounts for 8.2%, the boundary rule driver (including waiting triggers) 12.2%,
initial event staging 32.0%, and boundary event staging 26.8%. These also overlap.
The [Cantrip sample](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-cantrip-cycles/summary.json)
assigns 16.7% to allocation. These samples include initial cloning/disposal and
are not a throughput comparison. The full allocation trace identifies 931 map
clones from `TurnMachineState`, and substantial event-buffer growth, as concrete
remaining work; generic frame type names can reflect merged instantiations, so
their callers must also be checked. The subsequent
[200-game command diagnostic](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/parity-ten-diagnostics/command-profile.json)
puts 4.445 ms in 180 priority passes, 1.333 ms in ten payment choices, and
1.011 ms in twelve mana activations. Per-command clocks add overhead; use the
paired raw-game results for throughput.

## Baseline before compact payloads

Cantrip's object rows are materially smaller, and its position snapshots use
less memory in this game. That does not mean its complete running game or its
search forks use less memory. Undo capacity, retained history and sharing change
those comparisons.

## Measured layout

These are `size_of` values from the same x86_64 release executable, using Vizier
runtime `ed16e1074f` and Cantrip `0c86b29bb9`.

| Value | Vizier | Cantrip |
|---|---:|---:|
| Object row | 792 B | 480 B |
| Object ID | 8 B | 4 B |
| Location/zone | 16 B | 2 B |
| Top-level state header, excluding its heap | 720 B | 1,024 B |

The largest avoidable cost is Vizier's `ObjectRole`: **576 bytes in every
object**, even a library card whose role is `ZoneCard`. Its size is set by
`StackAbilityState` (576 bytes) and `SpellState` (528 bytes); ordinary permanent
state needs 96 bytes. Cantrip keeps its 240-byte stack items in a separate
vector. Its object is also plain `Copy` data in one contiguous vector, whereas
ours has nested owned/shared fields and lives in 16-row copy-on-write chunks.

A diagnostic enum with only `Spell` and `StackAbility` moved behind `Box`
measures **96 bytes**, making the otherwise identical object **312 bytes**:
480 bytes, or 60.6%, smaller than the original row. This was a layout result only.
It introduces allocation/indirection for stack payloads, whose clone and
mutation costs need measurement before adoption. A separate stack payload arena
is another option with a wider implementation scope.

Before compact payloads, each `MagicEventKind` was also 800 bytes and each
`CommittedEvent` 896 bytes, excluding allocations inside variants. Search stages these
events even when SHA and retained replay are disabled. Reducing the object row
may reduce event size as well, but the next-largest event variant must be
measured after the change; no event-size reduction is claimed here.

## Retained position memory

Requested memory includes the state header, state-owned heap and rules-readable
history. It excludes the catalog, undo storage, engine search tree, allocator
metadata and thread-local derived caches. Cantrip's external `Game.log` is
included because its rules read it; Vizier's `RulesHistory` is already inside
the state.

| Deck size per player | Position | Vizier | Cantrip | Vizier / Cantrip |
|---|---|---:|---:|---:|
| 60 | Opening | 128.65 KiB | 70.17 KiB | 1.83× |
| 60 | Terminal | 199.46 KiB | 121.82 KiB | 1.64× |
| 240 | Opening | 464.03 KiB | 240.33 KiB | 1.93× |
| 240 | Terminal | 539.40 KiB | 291.98 KiB | 1.85× |

These use each engine's native state snapshot behavior. Cantrip's clone omits
the journal/layer cache and copies vectors at their occupied length. Vizier
shares its existing backing capacities. All other owners are dropped before
counting the requested bytes released when the snapshot is dropped. They are
not process RSS measurements or equal-capacity reconstructions.

Cantrip retains former incarnations in its object vector: 134 opening and 170
terminal rows versus our 120 at 60-card decks; 494 and 530 versus our 480 at
240 cards. Vizier keeps separate last-known records. Despite those extra rows,
Cantrip's position remains smaller in this scenario.

Undo retention changes the answer. The original 60-card Cantrip state retains
a 163,840-byte journal buffer at the opening (12 occupied entries) and a
655,360-byte buffer at the terminal position (2,027 occupied entries), plus
boxed inverse payloads. Its original state alone totals 288.95 KiB and
906.56 KiB, respectively. Our Search state, after the usual journal trimming,
totals 128.65 KiB and 199.46 KiB. Those are different retention policies, not
evidence of a smaller Vizier object representation.

Sharing also reverses the fork comparison. An additional engine fork at the
60-card opening retains 13,396 extra heap bytes for Vizier versus 71,360 for
Cantrip; at the terminal position, 13,796 versus 123,932. The parent's backing
storage remains alive. These marginal costs must not be presented as complete
state footprints.

## What this says about the CPU gap

The latest raw-game comparison still measured Search at roughly 2.3–2.4×
Cantrip's thread CPU time, with substantial machine-load variation. The smaller
row is a plausible cache/copying advantage, not proof that memory layout
accounts for that entire gap. Initial forks are outside that timer.

The new Search cycle sample puts initial event staging at 32.0%, allocation at
19.3%, and state-based rule derivation at 8.2%. Memo lookup/insertion and derived
characteristics remain material. These categories overlap. Effect-program
evaluation is about 1.3%, so compiling the IR is not the leading opportunity
for this particular game. Reducing event staging and copying is the larger lead.

The compact-payload change above addresses the common object row but has not
closed the CPU gap. Separately, Cantrip's `unsettled` flag avoids
state-based work after writes that cannot affect it. Any corresponding Vizier
optimization needs a precise dependency classification and the existing
Checked full-reference comparison, including attachments, duration changes,
failed draws and continuous effects. Both are stronger leads than further SHA
work on Search, whose remaining resume hashing was about 1.3% of sampled cycles.

## Evidence

The [diagnostic](src/bin/engine-state-memory.rs) ran in three fresh processes;
all layout and memory results were identical. Its drivers checked the same
game's intermediate states and terminal life/winner. Standalone all-target
Clippy with allocation instrumentation passed. Runtime `ed16e1074f` separately
passed 196 shared-engine tests, 53 targeted MTG tests, workspace all-target
Clippy, formatting and the release game/hash/traversal smoke run.

- [Raw memory results](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/state-memory/run-1.json)
- [Source, binary and compiler identity](https://github.com/vishvananda/vizier/blob/d90c43addc4c5437f8eeaedf0e4fe1fe48d5ed83/tools/engine-comparison/results/2026-10-28/state-memory/metadata.json)
- [CPU and allocation comparison](RESULTS.md)
- [Reproduction command and measurement boundaries](README.md)
