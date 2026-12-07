# Consultation lookup experiment

Status: implemented

September 22, 2026. C5 of [expansion consolidation](expansion-consolidation.md).

The old planner searched the request vector and transition vector for each
revealed object. The replacement takes the revealed request suffix, sorts one
temporary vector of transition references, and binary-searches that index.
It emits movements in request order and retains the first matching transition
and its first successor. A missing transition or empty successor list still
omits that movement. An empty reveal suffix allocates nothing.

The index lasts for one preparation call. It adds no state cache, invalidation
rule, serialized field or alternate zone-change planner.

## Focused checks

The two engine tests compare against the old lookup, including reversed
transitions, missing transitions, empty successors and duplicate transitions.
The planner test compares knowledge events and checked/production reducer
results, including production replay, on empty, short, hit and no-match
libraries through 2,048 cards. Both pass. The release benchmark also compares
the movement vectors before measuring. Formatting checks pass.

These local checks do not complete the final compatibility or integration gate.
Defer those gates until the remaining planned changes are together, as the
owner requested. Reconcile the new tests into the final accepted inventory.

## Measurements

Command: `cargo test --locked --release -p vizier-magic --features allocation-profiling --lib consultation_ -- --include-ignored --test-threads=1 --nocapture`.
Run with Cargo's target directory in the composition worktree. Rust 1.98.0,
macOS x86-64, shared loaded host. Setup and zone planning are outside the timed
region. Each small case uses 51 samples; the long case uses seven.

| Library / revealed | Old key comparisons | Old / new median ns | Old / new allocations | Old / new allocated bytes |
| --- | ---: | ---: | ---: | ---: |
| 6 / 0 | 0 | 123 / 114 | 0 / 0 | 0 / 0 |
| 12 / 6 | 114 | 819 / 1,197 | 2 / 2 | 192 / 288 |
| 60 / 54 | 3,618 | 7,497 / 4,380 | 5 / 2 | 1,984 / 1,824 |
| 4,096 / 4,090 | 16,781,270 | 67,142,176 / 639,474 | 11 / 2 | 131,008 / 130,976 |

The new helper indexes one reference per transition and performs one binary
lookup per revealed request. Its logged input counts exclude sort and binary
search comparisons; do not compare them as equivalent work units with the
old key-comparison counter. Sorting and lookup bound the work by O(n log n).

The current harness runs the old samples before the new samples, so host load
can bias their medians. Treat these timings as diagnostic observations.
Before claiming a speedup, change the harness to interleave both paths, count
their comparisons, and repeat on the final combined source. The 12-card case
shows a small-input cost; these results do not prove whole-resolution speedup.

The preceding BTreeMap experiment also removed quadratic scanning, but used
692 allocations and 298,216 allocated bytes for the 4,096-card case, compared
with the old helper's 11 allocations and 131,008 bytes. The sorted-vector
experiment replaces that allocation-heavy approach.
