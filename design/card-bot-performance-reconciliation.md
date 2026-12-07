# Bot performance reconciliation

Status: active

Published on main in `bf4707dbe` after complete workspace and workflow validation.
The first signed integration batch is being monitored on that runtime.

The optimization branch includes published main `914f514c6` and has reconciled
`codex/bot-public-analysis` at `7cad897c0`. The bot branch adds shared engine
indexes and characteristics, selective memo inheritance, cheaper cursor-only
transitions, and rules-key/clone improvements. Main's scoped query boundaries,
player/team target controllers and world-enchantment behavior remain intact.

## New test cost and placement

The incoming branch adds 13 canonical Rust tests and removes none. The complete
declared repository selection is 2,580 tests. The merged engine executable lists
exactly the 1,211 engine tests declared by that policy. The policy's digest is
recomputed over the sorted names with their canonical trailing newline; this
also repairs the stale digest left by the preceding seven Oracle test additions.

Each incoming test passed three separate-process, serial runs with the ordinary
debug engine profile and optimized hashing dependencies. This was a shared host
with live integration running; these are observed runtimes, not reference-host
budgets or evidence for the complete publication target.

| Incoming coverage | Cases | Observed per-case range |
| --- | ---: | ---: |
| Warm index inheritance and child invalidation | 2 | 0.285–0.590 s |
| Wide/lord board pass derivation counters | 2 | 0.287–0.327 s |
| Verified memo exploration across five boards | 1 | 4.224–4.534 s |
| Flow actor versus projected actor exploration | 1 | 1.759–1.891 s |
| Memo invalidation, rollback, fork isolation and chain flattening | 7 | 0.277–0.334 s |

All 13 together took 9.504, 10.070 and 10.120 seconds, including process startup.
The two exploration tests also passed during the two-job batched engine run in
4.922 and 2.124 seconds. The remaining seven memo tests were canceled in that
run after an unrelated benchmark assertion failed; the separate runs executed
and passed all of them.

The final complete three-package run passed all 1,558 cases (1,211 engine,
295 wire and 52 game-host) in 254.54 s with two test jobs. It retained both
required lanes and ignored no tests. All 13 incoming tests passed there as well;
the largest took 5.07 s. The maximum observed in the earlier concurrent run was
5.15 s. These package timings include other tests and shared-host contention;
the compilation measurements below include the full bot changes and cannot be
attributed solely to the 13 added tests.

The first-cutover candidate subsequently passed the complete 2,570-test workspace
selection and every repository stage on prepared tree `2d3e41bf6`, committed as
`70f529c02`. All 13 incoming tests ran in the primary lane; their measured times
sum to 8.195 seconds, with a maximum of 3.839 seconds for memo exploration.
The primary workspace stage took 125.06 seconds with two jobs. Summed individual
times are not an isolated measurement of additional gate wall time. The broader
optimization branch's ten other new tests are outside this candidate's selection.

Keep these bounded engine correctness/counter tests in the primary lane. The
memo explore checks actual engine cache correctness, including stale entries
that a normal query never reads. Its measured cost does not justify replacing
that coverage with an optional sweep. It remains a candidate for fixture/setup
optimization against the two-second advisory target. Larger future seed, depth
or performance-distribution sweeps belong in the extended lane with a bounded
required counterpart. Moving a case to required analysis alone would not remove
its cost from card integration: the current full gate runs both required lanes.

## Reconciliation repairs

The initial complete-engine run passed 1,054 tests before two performance fixture
checks failed; another 155 cases were canceled, so this is not a package pass.
Neither failure was a timeout. The C4 and L200 fixtures assumed cloning discarded
the characteristic index, whereas the incoming implementation intentionally
shares it. Each measured sample now explicitly invalidates that index alongside
its existing memo reset, preserving the benchmark's cold-build measurement.

L200 also expected each of eight characteristic-count consumers to repeat the
earlier-layer derivation. They now share one such derivation per object. The
counter contract retains all 200 objects, 200 effects, eight count queries and
1,600 counted-object visits per sample, while requiring 400 indexed effect
candidates and 1,200 derivations. Final power, effect application, dependency
ordering and checked-index comparisons remain required.

The renderer/editor integration adds a separate memo for each static source's
pre-power/toughness view. L200 still makes 800 static-source visits per sample,
but now derives its four distinct sources only once each. Its exact derivation
contract is therefore 404: 200 full views, 200 earlier-layer views, and four
source views. The workload, count queries, indexed candidates, effect
applications and checked-reference requirements are unchanged.

The next three-package run passed 1,136 cases, including both repaired fixtures,
before X-proposals exposed the same cold-index assumption. All 421 canceled cases
then passed a diagnostic continuation from the preserved binaries in 137.37 s.
X-proposals now resets its proposal index before each sample, retaining its
200-effect scan, ordering and consumed-membership assertions. The complete
benchmark family was checked for other clone/index assumptions before rebuilding.

The structure check subsequently found the merged command file at 1,505 lines
and three unsupported document status labels. The state-based slice helper moved
unchanged into the existing command-boundary module, and the labels now use the
repository vocabulary with deployment details in prose. The helper body is
byte-identical to the passing full-suite source. All three packages rebuilt after
that move, and the existing `long_state_based_work_resumes_without_changing_events`
test passed in 0.02 s. Final all-target/all-feature Clippy and the structure check
passed. The full 1,558-case suite was not repeated after this module-only move;
this is still package reconciliation evidence, not a workspace acceptance gate.

## Evidence

Raw drivers, immutable executable copies and reports are retained under
`~/.vizier/card-build-optimization-20260913/implementation/`:

- `bot-reconciliation-build.log`: initial engine compilation passed in 2m18s.
- `bot-reconciliation-tests.json`: failed complete-package attempt and exact
  canceled results, bound to staged source tree and executable SHA-256.
- `bot-reconciliation-focused.json`: all 39 individual new-test executions
  passed with unchanged source and executable bytes.
- `bot-reconciliation-build-r2.log`: engine and wire/game-host consumer
  compilation passed in 6m43s with one Cargo job alongside live integration.
- `bot-reconciliation-tests-r2.json` and `bot-reconciliation-canceled.json`:
  exact failed/canceled results and the 421-case passing diagnostic continuation.
- `bot-reconciliation-clippy.log`: all-target/all-feature Clippy passed for all
  three affected packages before the final X-proposals fixture repair.
- `bot-reconciliation-build-r3.log` and `bot-reconciliation-tests-r3.json`:
  repaired three-package compilation in 3m06s and the complete 1,558-case pass.
- `bot-reconciliation-tested-r3.patch`: exact source patch for that full run;
  its hash and the unchanged moved helper are recorded in
  `bot-reconciliation-structure-cleanup.json`.
- `bot-reconciliation-command-r4.log`: all three packages rebuilt in 1m48s,
  followed by the one passing command-boundary regression after the module move.
- `bot-reconciliation-clippy-r4.log` and `bot-reconciliation-structure-r4.log`:
  final affected-package lint and repository structure pass.
- `bot-reconciliation-full-workspace-timings.json`: every incoming test's timing
  and lane in the complete candidate gate, plus its exact source and report hash.

The repository formatter checked all 57 roots, and the card-scale architecture
check passed. These checks and the package diagnostics do not replace the final
workspace or workflow gate.

No live configuration, main ref or worker process was changed. Complete workspace
and workflow verification, the controlled adoption rollout and end-to-end latency
measurements remain separate work in the
[optimization tracker](card-build-validation-progress.md).
