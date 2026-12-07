# Incremental State Hash Benchmark

Status: active

## Question

Measure whether a cached Merkle state root avoids the replay cost of hashing a
large, mostly unchanged authoritative state after every committed command.

The baseline is the complete dirty working tree captured in commit
`7d5fcb51bf5e8d664d4494f8ce3a09d0f9e7021a`. That baseline uses event codec 13
and state-hash profile 15. In particular, it no longer computes a complete
state hash for every event; it computes one for each committed batch and checks
one for each replayed batch.

## Workload

The synthetic state replaces the object arena with a high-churn snapshot:

- every slot is vacant at generation 2;
- the deterministic free stack contains every slot;
- each committed batch contains one `LifeChanged` event, alternating player
  one's life between 20 and 19.

This represents a long game that has retired many object identities. It is an
adversarial case for the flat hash because both the slot table and free stack
are authoritative and therefore traversed for every batch, even though the
event changes neither. It deliberately isolates unchanged-state hashing from
the cost of hashing large live object payloads.

Workload generation is outside the replay timer. During generation, the
incremental Merkle root is compared with a fresh full Merkle reconstruction
after every batch. The setup time printed by the harness includes these
correctness reconstructions and is not a production cost.

Each timed result is the median of three optimized runs. The order of flat,
Merkle, and reducer-only replay rotates between iterations. State cloning and
initial Merkle construction occur outside the replay timer. Initial flat and
Merkle construction costs are reported separately.

The flat case calls `MagicEngine::production_replay`. The Merkle case uses the
same production batch reducer and checks batch continuity, revision, event
chain, and the expected incremental root after every batch. `reducer_only`
uses the same reducer, including complete structural validation, but omits the
per-batch state-root check; it is an approximate lower bound rather than a
production replay mode.

## Prototype

`ExperimentalMerkleStateHash` partitions every authoritative `MagicState`
field into 17 domain-separated section leaves and combines those leaves in a
cached binary Merkle tree. The event kind determines which section roots are
dirty. A life change refreshes the instances, cursors, and event-chain leaves,
while retaining the cached object-arena leaf.

The Merkle root is not byte-compatible with the earlier flat state-hash
profiles. State-hash profile 23 now publishes this root. It has a frozen
known-answer vector, rejects profile 22 snapshots, and reconstructs the
complete root after every incremental replay update in checked, test, and
diagnostic builds. Ordinary hash publication continues to construct the full
tree; only replay retains the ephemeral incremental tree in this historical
benchmark. The [October live-engine optimization](engine-performance.md) also
retains it across accepted command batches without changing the hash profile.

This is a top-level prototype, not the final tree shape. Mutating one object
still rehashes the complete object arena, and mutating an instance still
rehashes all of that instance's nested regions and flows. A production design
should add page or entity leaves inside arenas and nested leaves inside game
instances.

## Results

Machine: Intel Core i7-9750H at 2.60 GHz, 16 GiB RAM, x86-64 macOS.

| Arena slots | Batches | Mode | Median | Events/sec | Relative to flat |
|---:|---:|---|---:|---:|---:|
| 100,000 | 1,000 | Current full hash | 16,426.692 ms | 60.9 | 1.00x |
| 100,000 | 1,000 | Merkle | 3,633.400 ms | 275.2 | 4.52x |
| 100,000 | 1,000 | Reducer only | 3,143.792 ms | 318.1 | 5.22x |
| 10,000 | 10,000 | Current full hash | 12,024.692 ms | 831.6 | 1.00x |
| 10,000 | 10,000 | Merkle | 1,394.330 ms | 7,171.9 | 8.62x |
| 10,000 | 10,000 | Reducer only | 1,059.543 ms | 9,438.0 | 11.35x |
| 0 | 100,000 | Current full hash | 2,969.573 ms | 33,674.9 | 1.00x |
| 0 | 100,000 | Merkle | 4,500.590 ms | 22,219.3 | 0.66x |
| 0 | 100,000 | Reducer only | 738.952 ms | 135,326.7 | 4.02x |

Initial root construction was 12.478 ms flat and 13.215 ms Merkle for the
100,000-slot state. It was about 1 ms for 10,000 slots. Snapshot-load
construction is therefore linear but paid once, rather than after every batch.

The 100,000-slot case spends 3.144 seconds in reduction and validation even
without a state hash. Merkle reduces the additional hashing work from about
13.283 seconds to 0.490 seconds, but structural validation becomes the dominant
cost. The 10,000-slot case shows the same transition and falls just short of
the 10,000 events/sec replay target even with no hash at all.

The runtime performance audit later added real live-state rows with 10,000
one-event command batches. On the same 2026-09-01 development machine, the O2
state reached 3,580 events/second with the current flat hash, 17,793 with this
incremental tree, and 269,564 reducer-only. The C4 state with 160 live objects,
96 effects, and 24 relations reached 1,671, 12,552, and 254,643 respectively.
The live-state result triggers the production rollout below; the earlier
retired-arena result remains an adversarial follow-up rather than a product
acceptance proxy.

Profile 23 batches shared ancestor updates and raises production replay to
31,979 events/second for O2 and 21,740 for C4. The C4 rotated process falls
from 168.9 billion to 93.3 billion retired instructions, a 44.7 percent
reduction. It adds no retained state cache. Nested collection trees and
incremental structural validation remain follow-up work for the separate
10,000-retired-slot adversary.

The zero-slot control shows that history length alone does not make the flat
hash pathological. The event log is not embedded in `MagicState`; only its
cursors and chain tip are. With a small state, the fixed cost of several
domain-separated leaf and path hashes makes this prototype 1.52 times slower
than the flat hash.

## Optimization plan

The pathological term is the product of committed batches and authoritative
state size. Implement the production optimization in the following stages.

1. Reduce fixed Merkle update work. Add a batched tree update that installs all
   dirty leaves before recomputing each shared ancestor once. Group the cursors
   and event-chain tip into a hot metadata subtree so every batch does not walk
   several overlapping paths independently.
2. Move dirty tracking into the mutation path. Have the reducer produce a
   typed footprint of the exact players, objects, regions, flows, and allocator
   operations it touched. Remove the parallel event-kind classifier, which
   currently over-invalidates sections such as the complete object arena for a
   player-only damage event.
3. Add nested trees for the large collections. Give generational arenas
   separate slot and free-stack trees, using entity or bounded-page leaves, and
   split game instances into player, team, region, flow, knowledge, and
   execution subtrees. Object-local and player-local mutations must update
   `O(log n)` nodes rather than a complete top-level section.
4. Make structural validation incremental. Validate the touched entities and
   their dependency edges inside the transaction, while retaining complete
   validation as the audit, fuzz, and test oracle. The measured reducer-only
   floor shows that this stage is required to recover the 10,000 events/sec
   replay target at large state sizes.
5. Apply a small-state policy. Either keep flat hashing below a measured
   crossover threshold or reduce the hot-path tree overhead enough that the
   zero-slot control no longer regresses. Re-measure the threshold rather than
   hard-coding it from the current machine.
6. Version and verify the rollout. Introduce a new state-hash profile, frozen
   known-answer vectors, dual flat/Merkle evaluation during migration, and
   differential replay tests before changing stored or network-visible roots.

After every stage, rerun the three workloads above and add live-object cases
that mutate one object, one region membership, and one player among 10,000 and
100,000 live objects. During workload generation, continue rebuilding the
complete Merkle root after every batch and require equality with the
incremental root. The acceptance target is no small-state regression, local
mutation cost independent of unrelated state size except for logarithmic tree
depth, and at least 10,000 replayed events/sec/core for the 10,000-object case.

## Reproduction

From this worktree, after an optimized build:

```sh
target/release/hash_replay_bench 100000 1000 3
target/release/hash_replay_bench 10000 10000 3
target/release/hash_replay_bench 0 100000 3
```
