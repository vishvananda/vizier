# Backend consolidation after the combined rollout

Status: active

Updated: 2026-09-07

The combined rollout is complete.
The owner's 2026-09-07 scope decision is to finish essential continuation
consistency, record remaining multiplayer work in the
[handoff](early-expansions/multiplayer-continuations.md), and sync origin/main.
Items 2 and 3 remain separate optimization follow-ups, not gates for this sync.
No deployment or new multiplayer behavior is included in that closeout.
This continues the owner's backend work; it does not add frontend feature work
or re-enable CI. The local required gate and runtime product limits remain
mandatory. Reference-group targets remain unchanged optimization obligations.

Continue from main `95839a727b217de9806543b488336319ed3705a8`, with the
continuation stack rebased onto it on `codex/backend-continuations-e2`.
This base includes the mulligan decision handoff, e1/e2 routing and damage-aware
autotap. The mulligan rollout deployed e2 and
switched new games to it. Preserve e1 and its four retained hosts. Before
publishing the continuation format, inventory e2's executable tuples and live
coverage; retain its existing host and use an available slot if the inventory
permits. Create another cohort only if retention or compatibility requires it.
Keep the four-host bound and the selected Vue release unchanged.

## 1. Carry evaluated values through staged resolution

Start with the draw-observation finding in the
[declaration review](early-expansions.md).
Construct an executable regression with discard replacement, a following
action and a computed operand. Check whether the program resumes its remaining
work, preserves the evaluated recipient and reveals only the drawn card.
Cover normal, checked, restored and work-yielded execution plus exact retries.
Then remove the partial raw-program decoder in favor of typed evaluated
operands and a persisted continuation for remaining work. Trace adjacent
draw/choice stage decoders for the same defect class; register the retained
ones in the architecture inventory until converted.

Preserve current Sindbad, Library of Leng, Jalum Tome and Bazaar behavior.
Do not implement a second evaluator or merely reject the new regression to
avoid completing the supported operation contract. Publish any required
codec/IR changes together, with full compatibility and retained-host planning.
Profile the resulting path before selecting further runtime changes.

The [staged-evaluation work record](backend-staged-evaluation.md) tracks the
executable regressions, shared evaluator traversal and remaining persistence
work. Its evaluator checks do not close this item.

## 2. Consolidate measured lifecycle work

Profile linked-exile release discovery on effect-heavy boards. If scanning
matters, use a game-owned candidate index with reducer invalidation and a
checked full-scan reference. Split group selection, release trigger and return
policy where this removes duplicate ownership; retain phasing's different
incarnation semantics. Preserve exact events, object generations, counter
restoration, attachments and old-game isolation.

Profile fresh large-state resident dispatch separately from retries. The
combined capacity row returns 825,354 response/checkpoint bytes at about
17 ms p95. Attribute evaluator, reducer, checkpoint encoding and host-copy
cost before changing the ABI. An optimized flow must retain authoritative
state in memory, durable event recovery, exact retry behavior and complete
portable replay. Do not replace required checkpoints with unverifiable state.
Coordinate a new cohort before exceeding the four retained-host limit.

## 3. Finish reference throughput work

Use `target/verify/combined-final-reference.json` as the source-edited baseline:
all 32 correctness stages pass, tests take 91.02/120 s, and no individual
limit fails. Four reference groups overrun. Separate their 43.02 s browser
adapter, 105.47 s release adapter and 9.21 s minimal-protocol preparation from
executed work. Keep prepared and source-edited reports distinct.

Profile repository self-tests (7.11 s), formatting (4.38 s), native execution
(49.28 s with three workers) and compliance execution (8.25 s). Candidate
investigations include repeated full-repository scans inside scanner tests,
recompiled immutable native fixture packs, replay of common fixture prefixes,
and batch load balance. Preserve the complete test inventory and assertions.
Measure direct-process retired instructions with immutable artifacts and
interleaved samples. Reuse the production compiler, parser, evaluator and
reducer; do not build cheaper alternate test implementations.

Run prepared reference verification after a measured change. Keep the
repository/Rust-check/Rust-test/compliance budgets at 8/28/20/5 seconds,
individual tests at two seconds, and the 120-second local test-only limit.
The normative local lane treats group overruns as advisory for publication;
this work remains open until its reference acceptance is demonstrated. Do not
claim that the prior source-edited report passes those group limits.

## Closeout

Essential consistency and all individual correctness/product-runtime checks
now pass; see the [final verification](backend-staged-evaluation.md#final-verification-and-approved-sync).
The owner approved syncing `129dfc6fa` and its closeout notes into main with the
120-second aggregate timing failure parked. Preserve that result and the
unchanged limits. This closes the essential-consistency scope; multiplayer and
broader optimization work remain separate follow-ups.

Record each accepted or rejected experiment, the exact old/new artifacts,
correctness and timing evidence, and any compatibility boundary. Update the
card process and audit instructions where a recurring cost or missing
consolidation escaped. Commit and push coherent verified increments. Close
the broader optimization work only after its measured obligations pass. The
current continuation closeout ends at verified mainline sync; it does not claim
deployment, complete multiplayer support or reference-budget acceptance.
