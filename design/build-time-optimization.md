# Rust Build-Time Optimization

Status: implemented

Updated: 2026-09-01

## Objective

Reduce source-edited verification wall time without weakening the production
correctness boundary, reintroducing unbounded incremental artifacts, or adding
a toolchain that is slower on the reference development machine. Preserve a
production-release verification lane for integration and publication while
making ordinary implementation commits cheap enough to verify and push
frequently.

The implementation follows measured critical paths rather than treating the
320-second repository gate as one opaque test run. The existing 120-second hard
limit continues to cover test execution only. Compilation and other preparation
remain measured and advisory.

## Diagnostic baseline

The 2026-09-01 source-edited repository run at `97d49380a` took 320.92 seconds.
Actual test execution was 47.95 seconds. The five Rust preparation stages took
214.62 seconds:

| Stage | Wall time |
|---|---:|
| Clippy, all targets and features | 22.57 s |
| Workspace test compilation | 45.69 s |
| Development boundary adapters | 37.28 s |
| Release compliance adapter | 102.62 s |
| Client transcript build | 6.46 s |

A copy-on-write source-edit reproduction with third-party dependencies retained
took 79.91 seconds for the release adapter and 47.14 seconds for the workspace
test topology. Exact warm repeats took 0.35 and 0.71 seconds respectively. The
release adapter's final binary compile-and-link unit took 1.95 seconds, so a
linker change cannot materially improve this path.

The optimized release critical path is the workspace chain
`vizier-content-magic -> vizier-magic -> vizier-magic-wire -> vizier-compliance`.
`vizier-content-magic`, `vizier-magic`, `vizier-magic-wire`, and `vizier-compliance`
contain about 186,000 Rust lines. About 33,500 of `vizier-content-magic`'s 62,300
lines belong to source compilation and rules-text ingestion.

The following diagnostic experiments are rejected as defaults:

- Cargo already selects the machine's 12 logical CPUs. Adding ordinary Cargo
  jobs has no unclaimed parallelism to expose.
- Nightly-style eight-thread frontend compilation increased the controlled
  release rebuild from 79.91 to 109.28 seconds.
- Lowering the hot release crates to optimization level 1 reduced the rebuild
  only to 71.45 seconds and no longer proves the production profile.
- Cranelift targets debug compilation, cannot replace the optimized production
  artifact, and does not provide the panic-unwind contract required by the
  canonical macOS Rust test lane.
- Incremental compilation remains disabled. It previously retained 34 GiB
  across feature topologies and is not needed for compiler-output caching.

Diagnostic timing reports live under `target/verify/build-analysis/results` and
are disposable, untracked evidence.

## Verification lanes

The repository has two complete local verification boundaries:

- **Fast correctness** runs every required repository, Rust, compliance, WASM,
  web, and browser check through an optimization-level-1 development
  compliance adapter. It skips only compilation and execution of the release
  adapter.
- **Production integration** is the default `scripts/verify.sh` lane. It builds
  the optimized compliance adapter and runs the same corpus through that
  artifact. It remains mandatory for systemic changes, batch boundaries,
  publication, and merge.

Focused card checks remain the narrowest ordinary card-development boundary.
Fast correctness is the commit and push boundary for non-systemic shared work.
Production integration runs periodically and at every boundary already named
by the rules-development process. A fast pass never substitutes for the
production lane where that process requires the production lane.

Both lanes must select the same canonical Rust tests and compliance cases. The
timing report records the selected lane and the adapter profile. CI and
reference-budget runs reject the fast lane.

## Work plan

### Phase 1: Publish the measured plan

Phase status: complete on 2026-09-01.

- Make this document the first current item in `design/work.md`.
- Preserve the rejected-experiment evidence so nightly, Cranelift, and linker
  investigations are not repeated without a materially different compiler or
  machine.
- Commit and push the plan before implementation.

Acceptance:

- The active-work index links this plan without copying its implementation
  detail.
- The worktree is clean after the planning commit.

### Phase 2: Add fast and production verification

Phase status: complete on 2026-09-01.

- Add `scripts/verify.sh --fast` as the complete correctness lane using the
  dedicated optimization-level-1 development compliance adapter.
- Keep the default lane and every reference-budget run on the release adapter.
- Reject `--fast` when reference budgets or the CI environment are active.
- Record `fast` or `production` in the JSON timing report.
- Test the stage inventory, adapter selection, argument conflicts, canonical
  Rust selection, and test-execution budget classification.
- Update `design/test-lanes.md` and the rules-development process with the
  commit, batch, and publication boundaries.

Acceptance:

- Fast and production inventories differ only in native adapter preparation
  and the adapter path used by conformance.
- Both lanes run the same canonical Rust tests and compliance corpus.
- The release adapter remains mandatory in the default lane.
- The verifier self-tests and focused script checks pass.
- Commit and push the phase independently.

### Phase 3: Remove avoidable development-profile work

Phase status: complete on 2026-09-01.

- Build only the browser boundary executable in the production lane; the
  development compliance executable is needed only by the fast lane.
- Set the ordinary development profile to `debug = 0`. Keep full debugger
  symbols exclusively in the existing `dev-debug` profile.
- Keep the test profile at `debug = 0` and incremental compilation disabled.
- Measure both adapter preparations with Cargo timings after a representative
  central edit.

Acceptance:

- The production lane does not compile an unused development compliance
  adapter.
- `cargo build --profile dev-debug` still requests full packed symbols.
- Fast conformance and production conformance both pass.
- The production browser preparation does not regress from the 32.50-second
  diagnostic baseline, subject to normal machine variance.
- Commit and push the phase independently.

Evidence: the one-time profile transition built both fast-lane adapters in
47.29 seconds. The production browser-only topology built in 34.25 seconds,
within normal variance of the 32.50-second diagnostic. The development adapter
passed all 831 compliance cases, and `dev-debug` emitted full packed symbols.

### Phase 4: Share bounded compiler outputs across worktrees

Phase status: complete and rejected on 2026-09-01.

- Add a repository Rust compiler wrapper that delegates to `sccache` when it is
  installed and otherwise executes the pinned compiler directly.
- Configure Cargo to use that wrapper without making `sccache` a prerequisite.
- Default the shared cache to a bounded 10 GiB unless the developer supplied a
  different bound.
- Add deterministic wrapper tests for direct fallback and cache delegation.
- Document installation, statistics, and pruning. Do not share one Cargo target
  directory among concurrent worktrees.

Acceptance:

- A machine without `sccache` builds exactly through the pinned compiler.
- A fake or installed `sccache` receives the compiler command and the bounded
  cache setting.
- Incremental compilation remains disabled.
- A two-worktree trial records hits for an unchanged shared-head build before
  the cache is described as effective; absence of the optional binary never
  fails verification.
- Commit and push the phase independently.

Result: do not add the wrapper. An installed `sccache` 0.17.0 trial kept each
Cargo target isolated and bounded the shared cache at 10 GiB. Two clean target
directories at the same source checkout took 17.52 and 16.99 seconds; the
second build had 0 hits and 30 Rust misses. Repeating with
`SCCACHE_BASEDIRS` over both targets took 16.21 and 15.57 seconds and again
reported 0 hits and 30 Rust misses. Cleaning and rebuilding the identical
normalized target took 15.77 seconds with 0 hits and 15 Rust misses. The trial
therefore failed its effectiveness acceptance condition, and the experimental
wrapper was removed. Cargo's existing target artifacts remain the useful local
cache; the bounded cleanup policy remains unchanged.

### Phase 5: Separate runtime content from source compilation

Phase status: complete on 2026-09-01.

Introduce a `vizier-content-magic-compiler` package above the stable
`vizier-content-magic` runtime package:

```text
vizier-content-magic             typed runtime model, artifact codec, validation,
                           hashing, and rules-text rendering
vizier-content-magic-compiler    source adapters, AST, Oracle compiler, evidence,
                           audits, and cardpack authoring tools
vizier-magic                 depends on vizier-content-magic at runtime; its optional
                           compiler surface depends on the compiler package
vizier-compliance          depends on both through the compiler facade
```

- Preserve one canonical runtime type for every cardpack fact. The compiler
  package reuses and reexports runtime types; it must not copy the model or
  serialize facts merely to cross the crate boundary.
- Move the existing compiler feature and compiler-only binaries into the new
  package. Update scripts and policy descriptions to name the package rather
  than a feature on the runtime crate.
- Keep `CardPack::from_artifact` in the runtime engine path. Keep source and
  overlay compilation behind the optional compiler dependency.
- Move or expose narrow typed runtime constructors only where the compiler
  genuinely needs them. Do not make internal fields public to avoid designing
  an API.
- Retain artifact bytes, compiler hashes, ruleset hashes, canonical state
  hashes, rendered rules text, and compliance observations.

Acceptance:

- `cargo tree -p vizier-magic --edges normal` contains `vizier-content-magic` but not
  `vizier-content-magic-compiler`.
- `cargo tree -p vizier-compliance --edges normal` contains both packages.
- Runtime crates compile with no source parser, JSON, or compiler dependency.
- Existing runtime and compiler unit tests, cardpack verification, focused
  conformance, and the production lane pass unchanged semantically.
- A compiler-only edit no longer rebuilds `vizier-magic` or
  `vizier-magic-wire`; capture this with Cargo timings.
- Commit the runtime boundary, compiler consumers, and timing evidence as
  coherent increments, pushing after each green boundary.

Evidence: `vizier-content-magic` now contains 24,518 lines of runtime Rust and has
only `vizier-core` and `vizier-rules` as normal dependencies. The 39,271-line
source compiler, its 245 passing unit tests, one ignored release-capacity test,
and all three authoring binaries live in `vizier-content-magic-compiler`; the 53
runtime unit tests remain in `vizier-content-magic`. The vertical-slice artifact
verification and card-scale architecture ratchet pass without a semantic debt
change. The normal `vizier-magic` dependency tree contains `vizier-content-magic` but
not the compiler package, while the compliance tree contains both. After
touching `compiler_fingerprint.rs`, a verbose normal `vizier-magic-wire` check
reported `vizier-content-magic`, `vizier-magic`, and `vizier-magic-wire` as fresh and
finished in 0.35 seconds. The one cold all-target, all-feature transition check
passed in 146 seconds and was not repeated after crossing the cold-run advisory
limit.

### Phase 6: Pilot test topology cleanup

Phase status: complete on 2026-09-01.

- Use Cargo timings after Phase 5 to identify the largest remaining duplicate
  normal-library and unit-test-harness compilation.
- Move one black-box domain from an internal unit-test module to an integration
  test or dedicated test-support boundary without exposing engine internals.
- Compare source-edited test compilation, selected test identity, and runtime.
- Keep the migration only if it reduces wall time and review complexity. Record
  a rejection otherwise; do not mechanically move all 962 tests.

Acceptance:

- The canonical test-selection fingerprint changes only by reviewed test-name
  moves and retains every invariant.
- The pilot produces a repeatable wall-time improvement. If it does not, this
  phase closes with the rejected result and no speculative reorganization.
- Commit and push an accepted pilot independently.

Evidence: the post-split source-edit report still identified the
`vizier-magic` unit harness as the largest duplicate compilation at 60.6 seconds,
above its 33.7-second normal library. The two complete-game tests now form a
black-box integration target: they load the immutable vertical-slice artifact
and use only public engine and state APIs, with no test-support visibility
added. Two source-edit samples with the pilot took 49.02 and 55.98 seconds; the
integration target occupied 1.9 to 2.0 seconds. A controlled restoration of the
unit-test topology took 85.03 seconds and put 58.6 seconds back on the unit
harness critical path. The reviewed selection remains 962 tests: 246 names
moved with the compiler package and the two complete-game names moved from
`vizier_magic::game::full_game_tests` to `full_game`.

### Phase 7: Re-profile and close

Phase status: complete on 2026-09-01.

- Run focused checks after every implementation commit and the production lane
  at the final integration boundary. Do not wait for disabled CI between
  commits.
- Capture one bounded representative source-edit run. Stop it at 120 seconds
  rather than repeating a cold experiment that reaches that advisory ceiling.
- Capture three unchanged-worktree fast runs and one production run. Record
  wall, CPU, cache state, compiler version, and per-stage times.
- Compare build preparation separately from test execution. The 120-second
  correctness limit remains test-only.

Acceptance:

- Fast correctness removes the 80-103 second release preparation from ordinary
  commit verification.
- Compiler-only edits do not invalidate the runtime engine chain.
- Production integration still exercises the optimized adapter.
- Managed Cargo artifacts remain under 20 GiB and the optional shared compiler
  cache remains under its configured bound.
- Update this plan to `Status: implemented`, move its active-work item to
  completed, commit, and push the closeout.

Evidence: all closeout reports were captured on the unchanged
`7aeee40a4` head with Rust/Cargo 1.98.0, 12 logical CPUs, Python 3.14.3,
Node 26.0.0, and populated local target artifacts. The canonical selection is
963 Rust tests, and both verification lanes execute the same 839 compliance
cases.

| Lane/sample | Wall | CPU | Preparation | Tests |
|---|---:|---:|---:|---:|
| Fast 1, source-edited caches | 290.63 s | 635.40 s | 217.01 s | 73.62 s |
| Fast 2, unchanged | 197.64 s | 298.96 s | 132.76 s | 64.88 s |
| Fast 3, unchanged | 162.51 s | 283.84 s | 103.34 s | 59.17 s |
| Production integration | 315.48 s | 1,198.49 s | 241.47 s | 74.01 s |

The three fast samples have medians of 197.64 seconds wall, 132.76 seconds
preparation, and 64.88 seconds test execution. All test samples remain below
the 120-second correctness limit. The source-edited fast sample is 30.29
seconds faster than the 320.92-second baseline even though the baseline ran
fewer compliance cases.

The production release adapter took 127.61 seconds after its inputs changed;
the corresponding fast adapter took 21.45 seconds on the first fast closeout
run and 0.35 to 0.36 seconds on the next two unchanged runs. The release build
completed immediately after the 120-second polling boundary and was not
repeated. A representative populated-profile compiler-package edit rebuilt the
fast adapter in 113.77 seconds. Initial population of the new profile crossed
the cold-run ceiling and was stopped once; finishing the retained Cargo tail
put its one-time total near 261 seconds. This cost is accepted because ordinary
card fixtures and data do not invalidate the binary, while the production lane
continues to prove the actual release profile at systemic and publication
boundaries.

An optimization-level-1 adapter reduced the 831-case corpus from roughly 41
seconds in unoptimized development to 9.62 seconds. Full-gate load then exposed
two batch-style dual-land cases just above the per-test ceiling. Reusing
canonical one-mana creatures reduced unnecessary catalog overlays, and
replacing the two ten-action aggregates with ten card-specific two-action cases
put the slowest replacement at 0.130 seconds. The resulting 839-case corpus
passes with no case over 0.59 seconds in the focused closeout sample.

Managed Cargo artifacts occupy 14 GiB, including 390 MiB for the bounded fast
profile, below the 20 GiB cleanup threshold. No optional shared compiler cache
was retained.

The next useful performance target is not Cargo or linking. On the two settled
fast runs, `card-sets` alone took 48.30 to 70.02 seconds, while all unchanged
Rust preparation combined was about 14 to 18 seconds. Future work should
profile and deduplicate card-set parsing, rendering, and artifact checks before
revisiting compiler threads, Cranelift, `sccache`, or linkers. Revisit those
rejected tools only after a materially different compiler, cache implementation,
or machine changes the evidence.

## Commit and push discipline

Each phase ends with the narrowest relevant verification, one coherent commit,
and an immediate push. Run the larger production lane at Phase 2, after the
compiler/runtime boundary, and at closeout. Do not wait for disabled hosted CI
between increments.
