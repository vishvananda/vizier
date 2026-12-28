# First card validation optimization cutover

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

This is the first deployment slice of `design/card-build-validation-optimization.md`
on `codex/card-build-optimization-20260913`. That branch retains the complete
optimization implementation and its remaining acceptance work. This slice removes
the duplicate coordinator validation while retaining the current full engine,
analysis, consumer, product and publication obligations. Subsequent lane and cache
changes still need their own acceptance evidence; the two-minute feedback and
five-to-ten-minute publication targets remain the full objective.

## Candidate

The cutover branch starts from published main `914f514c6`, reconciles
`codex/bot-public-analysis` at `7cad897c0`, and carries the
[completed-preflight adoption contract](card-build-validation-optimization.md#preflight-adoption).
The bot merge keeps main's scoped queries, player/team target controllers and
world-enchantment handling. Three benchmark fixtures explicitly reset their
clone-shared indexes before measuring cold work; L200's counters retain all
objects, effects and count visits while recognizing earlier-layer memo reuse.
The unchanged state-based slice helper lives in the existing boundary module,
keeping the command file below the repository limit.

The runtime includes these already implemented optimization changes:

- Durable validation timing, including failed attempts and the first request.
- The full validation plan exposed before expensive work, with operational
  limits and early formatting, architecture, structure and lint checks.
- Signed complete preflight transport and coordinator adoption, with stopped
  producer groups, retained evidence and exact-source publication checks.
- Same-executor reuse after report wording repair, with changed authority,
  hidden source edits, environment changes and damaged evidence rejected.
- Test-profile optimization of `vizier-core` and `sha2`, retaining debug
  assertions and overflow checks while leaving the engine test crate unoptimized.

Normalization, per-packet checks and the full verifier still execute on the
producer. The coordinator adopts their exact completed result once. Independent
node/base-probe receipt reuse, conditional consumer removal, stable build slots,
packet unions and batched Oracle refresh remain on the broader optimization
branch. This candidate grants none of their validation credits.

## Test cost and coverage

The preceding main declared 2,557 canonical tests. The bot branch adds 13 and removes
none, giving the published candidate 2,570. Every preexisting required test and both required
lanes remain. The additional ten tests in the broader optimization branch cover
its later puzzle/Oracle changes, which this slice does not introduce.

On the reconciled optimization source, all 13 bot tests passed three serial timing
runs totaling 9.504, 10.070 and 10.120 seconds. Eleven bounded index/memo/counter
tests took under 0.6 seconds individually; the two explores took 1.76–1.89 and
4.22–4.53 seconds. The highest observed explore under concurrent verification was
5.15 seconds. These required engine checks remain in the primary lane; no new
long sweep is added to routine card integration. Existing expensive analysis
checks retain their separate required allowance.

The [hashing profile](card-native-test-profiles.md) previously reduced a complete 1,198-test engine package run
from 119.49 to 94.53 seconds on the same source, with assertions, inputs and
overflow checks retained. Whole-engine test optimization was rejected because
its compilation cost outweighed execution savings. These are package measurements,
not a claim about this candidate's end-to-end latency.

The larger reconciled branch also passed all 1,558 engine/wire/game-host tests,
then its unchanged helper relocation passed the existing command-boundary test,
all-target/all-feature affected-package Clippy and structure checks. The exact
candidate subsequently passed its complete workflow receipt and publication gate.

## Enablement and rollback

Keep `adopt_preflight: false` until the matching tested runtime is prepared on
worker and coordinator. Freeze these tooling inputs, run the complete separate
workflow lane once, and retain its receipt. Engine batches reuse that receipt;
they do not run the workflow suite. Reconcile and validate current main, then
switch at a boundary that preserves the live batch and its owned processes.

Enable adoption for one real batch on both sides. Observe that the worker's
successful deterministic validation is retained and the coordinator performs
no normalization, compilation or test execution before existing semantic review
and publication. Check release of reservations, successful push and settlement,
then expand to several batches. Continue the full optimization measurements,
including failed attempts and at least twenty real validation attempts.

Rollback occurs after settling an adopted batch, preserving archives and history.
Disable adoption on both sides for subsequent requests; an older runtime must
not consume an in-flight adopted receipt. A changed runtime or source never
inherits a passing receipt merely because a prior result says `passed`.

Current state: `bf4707dbe` is published on main and runs both local services and
the Ralph coordinator. Its complete workflow lane passed all 275 modules in
467.00 seconds; its final full repository gate passed in 278.98 seconds with
warm preparation. The first signed batch, `11a8ecb6ade2243cc22513fe`, resumed
the retained card checkpoint on this main. Adoption and settlement are still
being monitored. The broader branch retains the remaining lane and build work;
see [implementation progress](card-build-validation-progress.md).
