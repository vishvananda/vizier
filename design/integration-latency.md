# Integration latency

Status: active

The owner's bar (2026-10-04): a batch integrates in under an hour in the
ordinary case. Batch 66954988 took five and a half hours for one round and
continued as a second attempt; this page records where the time went and the
changes, in order of leverage. The first three have landed.

## Where the time went

The round's own log shows six narrow preflight passes of about sixty minutes
each, one new class of finding per pass, with little model time between them.
Measured on the last pass (00:32 to 01:33 UTC):

| Stage group | Minutes |
|---|---|
| Python tests, format, structure, architecture | 17 |
| clippy | 4 |
| Rust build and test selection | 2 |
| workspace tests | 7 |
| case-parse (607 changed cases) | 8 |
| changed cases | 5 |
| conformance (8,086 cases) | 5 |
| card-sets preview | 9 |
| analysis tests | 2 |

What each pass found: (1) a shared overlay-rendering failure, two lints and
test expectations; (2) a clippy-exposed hash-tag collision (Ascend reused
main's max-speed tag) and a characterization mismatch; (3) Ascend reusing an
existing designation ID; (4) the Ascend arm pushing the action planner over
the function-size lint; (5) four cases over the six-second CPU budget, fixed
by removing the cantrip renderer's catalog cloning (7 s to 1.4 s); (6) clean,
full started. Five hours of corpus stages re-ran to learn findings a
five-minute lint tier reports together.

Why this batch in particular:

- **Stale candidates.** All four foundations (ascend, flanking, horsemanship,
  destroy-target) were built on `bc5ecca3a`, an October 2 base dozens of
  landings behind main, and the card packets on two other old bases. Every
  tag collision, designation reuse and shared-owner consolidation the
  integrator repaired was two weeks of divergence being merged. A reviewed
  backlog of about 45 packets behind one three-to-four-hour integrator lane is
  what ages candidates.
- **Four 40-to-68-file foundations in one batch.** Batches with at most two
  foundations settle in one to two hours (d1ad2532 1.25 h, 0a656eb1 1.85 h);
  the four-foundation batches take four to eight and reach the six-hour
  deadline (c399d617, 5ff5d6ff, 66954988).
- **Collision-prone allocation.** New mechanics hand-pick trigger and
  condition tag numbers and designation IDs; whichever lands second collides.

## Changes

1. **Narrow runs in two tiers** (landed). The fast tier is format,
   architecture, structure, clippy, the Rust test build and the selection
   delta. A finding there ends the run with `tier: fast`, `skipped` naming
   the long stages and a `next_action` saying so; the long tier (workspace
   tests, case-parse, changed and declared cases, the corpus, the card-sets
   preview, the Python modules) runs only on a tree the fast tier accepts and
   then still reports every finding at once. The integrator prompt tells the
   model to commit lint and test-expectation repairs before the long tier.
   Expected effect on a round like 66954988: four of the six passes shrink
   from an hour to under ten minutes.
2. **At most two typed foundations per batch** (landed): `max_foundations`
   in the coordinator config, default 2, bounds `batch_members`; a foundation
   past the cap waits for the next batch while the cards behind it are taken.
   `compose` records the limit beside `batch_size`.
3. **Narrow runs the PlayerView boundary** (landed). The gate's conformance
   stage runs every case through both boundaries; narrow ran the native one
   only, so c5a3cbb0 learned ten `Graph(IncompleteKnowledge)` failures in the
   gate, an hour after narrow passed. See [gate parity](gate-parity.md).
4. **Reuse the adapter build across passes.** Each pass rebuilt the
   compliance adapter; keying the build on the tree's Rust inputs, as the
   narrow stage reuse already keys stages, saves about ten minutes a pass.
5. **Rebase stale candidates at compose.** When a reviewed packet's base is
   far behind main (a count of landings, not days), seed a `rebase-reviewed`
   editor turn before freezing it, so the merge work moves from the Sol
   integrator turn to a Luna editor. The cutover's `rebase-reviewed` tooling
   does the rebase; the rule and its threshold are open.
6. **Collision-free tag and designation allocation.** A registry file in main
   or content-derived identifiers, so the second mechanic to land cannot
   collide with the first and the finding class disappears from integration.

7. **Narrow normalizes before it checks, and the gate reuses what passed**
   (built 2026-10-16, `codex/integrator-gate-reuse-20261016`). Batch
   02fb90ddb8's round 1 (2.2 h) measured: narrow 49 min, 27 of them
   normalization-0 and the card-sets check on a scratch copy; full 66 min, of
   which normalization 12.3 (533 + 204 s) and the gate 37, where clippy
   (152 s), the test build (281 s), the corpus (139 s) and card-sets (221 s)
   ran again because normalization had rewritten 51 of the 92 paths the compile
   reads and 83 the corpus reads after narrow passed; and narrow's workspace
   tests failed the twelve characterization shards every round, since they ran
   before the refresh re-recorded the baseline. Narrow now runs full's
   normalization on the batch tree itself after its lint tier, so its compile
   tier, tests, cases, the gate's card-sets check and the corpus run on the
   tree the gate checks: on the unchanged tree full adopts the
   characterization refresh, runs publication preparation again (the retained
   stage rule adopts only the stage whose post tree is HEAD) and the gate takes
   those passes (`card-sets` joins the reusable stages). Measured on that
   round's tree (dry run on alpha, 2026-10-16, the host shared with a full
   gate): narrow 49 to 31 min (lint 47 s, normalization 11.2 min, clippy 2.0,
   test build 3.8, long tier 12.6; the preview's 27 min gone and the twelve
   shards passing), the gate 2227 to 1334 s with format, structure, clippy, the
   test build and card-sets reused (the corpus, 140 s, reuses too once a
   passing narrow reaches it), so full goes from 66 to about 46 min and the
   round from 132 to about 95. Still to take: `workspace-tests` reuse (507 s),
   which needs publication to accept narrow's selected-test inventory for a
   reused row, and adopting normalization-0 (533 s) on the tree the whole
   retained chain produced.

## Measuring

A batch's `integration.json` records each round's narrow passes with their
tier and duration; the dashboard's batch row shows round time. The bar is
met when the median settled model batch takes under an hour from freeze to
publication over a week of batches.
