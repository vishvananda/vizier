# Native card test profiles

Status: active

This study implements the profile investigation in the
[card validation plan](card-build-validation-optimization.md). It measures a
complete engine package, not the full workspace, merge gate or publication path.

## Measurement

Source `9ba52d6bd` was clean for all three builds. The host was an Intel
MacBookPro16,1 with 16 GiB RAM, Rust 1.98.0 and macOS 26.3. Builds used two Cargo
jobs; tests used two processes. No other Cargo or rustc process was observed at
the start of a build or test comparison. Other host services remained running.

Each build selected `vizier-magic --all-features --lib`. Cargo's resulting test
executable was copied outside its mutable output directory, made read-only and
bound to its SHA-256, source commit, build command and Cargo artifact record.
Every variant listed exactly the same 1,198 tests. The production runner's
primitives executed 1,185 primary tests in serial batches of up to 32 and 13
required analysis tests in individual processes. All tests passed; none was
ignored or removed. The package excludes the other crates' required analysis
tests and therefore supplies no complete analysis or gate receipt.

| Profile | Package build | Primary tests | Analysis tests | Build + tests |
| --- | ---: | ---: | ---: | ---: |
| Existing test profile, optimization level 0 | 100.30 s | 72.48 s | 47.01 s | 219.79 s |
| Existing fast profile, optimization level 1 throughout | 383.66 s | 11.98 s | 7.48 s | 403.13 s |
| Test profile with only `vizier-core` and `sha2` at level 1 | 96.96 s | 54.97 s | 39.56 s | 191.50 s |

The third-party build caches were not identically warm: the fast profile had a
new output directory, while the test profile retained existing dependencies.
These are observed package builds, not controlled source-edit compile medians.
The large engine test crate also spent more than four minutes in rustc during
the fast build. Its execution saving does not justify using that profile as the
default for this editing path.

The hashing override reduced complete package test execution from 119.49 to
94.53 seconds, about 21%. Summed child CPU time fell from 232.71 to 183.90 seconds.
The largest observed test child RSS was 85.54 MB before and 89.47 MB after.
The build measurements do not establish a compile-time improvement.

Three focused repeats per variant used the preserved executables without
sampling, in baseline/override, override/baseline, baseline/override order. Each
run used one test process to compare the same three cases without competition
between tests. All 18 executions passed.

| Focused case | Baseline mean | Hashing override mean |
| --- | ---: | ---: |
| First random-root audit | 2.566 s | 2.281 s |
| Departed reference and private histories | 6.167 s | 5.266 s |
| Targeted payment search | 36.679 s | 29.660 s |
| Complete focused run | 45.413 s | 37.209 s |

The focused mean improved about 18%. The complete runs ranged from 45.19 to
45.63 seconds before and 36.90 to 37.69 seconds after. This is a repeated
executable comparison, not the source-edited or production p95 acceptance series.

## Why hashing

An initial ten-second sampling window in the targeted-payment regression found
261 of 836 test-thread stack samples under canonical hashing or its SHA
implementation. Equivalent counts were 116 of 554 for the departed-reference
test and 35 of 215 for the first random-root audit. These are approximate
subtree categories from mangled symbols, not exact per-operation CPU accounting.
Sampled runtimes are not used for the comparison table.

`CanonicalHasher` lives in the small `vizier-core` package. Optimizing it and
`sha2` removes unoptimized canonical-field writes and compression overhead without
optimizing the much larger engine test crate. Cargo artifact records confirm
that debug assertions and overflow checks remain enabled for all three
variants. The override changes neither hash format nor production release
settings.

All four seeded root audits retain every existing audited decision and exact
reconstruction assertion. The private-history pair retains its distinct LKI,
revision and event histories and both viewers' comparisons. The targeted-payment
search retains depth one, 16,384 nodes, 655,360 rules work and its completion,
interruption and action assertions. No invariant is moved to an optional lane.

## Evidence and remaining work

Raw evidence lives in
`~/.vizier/card-build-optimization-20260913/implementation/`:

- `native-mtg-{baseline,fast,hash}-build.json` and accompanying Cargo JSONL/logs
  record each build and available disk before and after it.
- `native-mtg-{baseline,fast,hash}-full-1.json` records every actual test result,
  process mode, wall/CPU time and preserved executable identity.
- `native-profile-*.sample.txt` retains the stack samples; accompanying summary
  JSON files describe the approximate categorization.
- `native-mtg-profile-environment.json` and `native-profile-package.py` retain
  the host/tool versions and diagnostic driver.
- `native-mtg-focused-comparison.json` summarizes the six interleaved runs;
  their individual reports retain every result and raw duration.
- `native-mtg-default-build.json` proves that ordinary Cargo, using the new
  checked-in profile and no command-line override, produces exactly the same
  executable SHA-256 as the tested override. This warm check took 0.34 seconds.
- `native-profile-final-checks.json` records all 24 actual core tests, including
  the frozen canonical known answer, and the repository structure check.

The hashing override is now the test-profile default on the isolated branch.
Controlled source edits, normal concurrent workload measurements, other native
packages, full workflow/product checks and the representative publication series
remain required by the parent plan.
Neither the two-minute feedback target nor five-to-ten-minute publication target
is established by this package study.
