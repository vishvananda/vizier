# Rust test executable generations

Status: implemented

Implemented in the isolated optimization branch. Complete reusable-node input
closures, authenticated result reuse and rollout remain in the
[optimization plan](card-build-validation-optimization.md).

The canonical runner's compile/run handoff now uses manifest schema 2,
`rust-test-executables-v2`. Each entry binds the executable's actual SHA-256,
size and executable mode, package identity, target kinds and source path. The
manifest also binds the exact Cargo command, checkout path, actual workspace
input content, Cargo configuration, compiler/Cargo versions, host identity and
environment. It also inventories the resolved dependency graph, external package
sources, installed Rust binaries/libraries and resolved compiler/linker tools.
Environment values are hashed. The timing-output destination is
excluded because changing the log destination does not change Rust behavior.

Before capturing inputs or invoking Cargo, the native runner sets `PWD` to its
actual checkout and `TMPDIR`, `TEMP` and `TMP` to an owned `.native-tmp` directory
inside its Cargo target. It removes inherited shell bookkeeping (`OLDPWD`,
`SHLVL`, `_`), SSH transport metadata (`SSH_CLIENT`, `SSH_CONNECTION`, `SSH_TTY`)
and the frontend-only `VITE_VIZIER_BUILD_ID`. Compilation and test
execution both receive this environment; these values are not merely omitted
from a cache key. The caller's environment is restored afterward, so web builds
retain their committed frontend identity. All remaining environment values,
including unknown semantic inputs and compiler settings, remain bound.

This prevents a new batch's temporary paths or a new frontend build ID from
invalidating every Cargo profile in a stable checkout. A real Cargo regression
changes all of those caller values, verifies unchanged executable timestamps,
runs the private executable with the stable environment, then changes a separate
semantic input and observes a rebuild and the changed behavior. Characterization
probes apply the same values before input capture, compilation and the final
input comparison, including the disposable fallback. Temporary directory aliases
are rejected. Cache-miss diagnostics name changed environment keys and context
fields without exposing their values. These checks belong to the workflow lane.

The workspace inventory includes tracked and unignored files, missing tracked
files, explicit absent Cargo/toolchain settings, and ignored inputs below the
declared source, fixture, policy, script, design and research roots. Generated
Python bytecode is excluded. File hashing rejects symlinks and special files;
named pipes cannot block the reader. Inputs and executable bytes are checked
again after execution. This catches old-timestamp content replacements and
changes during compilation or test execution.

Execution uses private read-only copies under
`target/verify/rust-executables`, never hard links to mutable Cargo outputs.
Unchanged executable bytes reuse an object at `objects/SHA256/BINARY`. A
nonblocking per-object lock protects publication of a finished copy; a busy,
damaged or unusable object index uses a new `generation-*` directory. This
fallback neither waits for another writer nor overwrites earlier evidence.
Cargo fingerprint discovery excludes this private evidence directory, so an
aliased object index cannot block later compilation before the fallback runs.
Copying uses filesystem clones where available and verifies both source
and destination bytes. Each entry retains its
original build path so a same-input compile cannot silently accept a damaged
Cargo output. The normal slot quota includes these copies; it reclaims only a
quiescent slot's disposable target. Per-generation eviction outside that owned
slot remains part of host-wide cache lifecycle work.

External directory inventories include membership, empty directories, file
bytes and directory aliases with cycle references. Relative tool paths resolve
from the Cargo checkout. Cargo dependency-resolution errors retain the compiler's
diagnostic instead of hiding it behind an inventory failure. These inventories
are checked before and after execution without relying on external file mtimes.
External input changes invalidate Cargo fingerprints without modifying dependency
sources. Cargo-selected program paths now bind actual bytes through configuration
files, includes, command-line overrides and environment settings. Native
SDK/header/library inputs, flags selecting additional tools or resources, wrapper
dependencies and runtime external resources still need a complete closure before
authenticated result reuse can be enabled.

## Cargo configuration and selected tools

The configuration inventory follows Cargo's hierarchy, legacy filename choice,
include ordering and defining-directory paths. It records optional-file absence
and config aliases as well as content. Command-line config files and inline
overrides reach dependency resolution and tool inspection together. Child
environment values retain their force/relative behavior and are hashed in the
record. These rules follow the
[Cargo configuration reference](https://doc.rust-lang.org/cargo/reference/config.html)
and are exercised with actual Cargo invocations. The direct `RUSTC` environment
override wins even over `--config build.rustc`; a regression checks that observed
behavior rather than assuming all environment spellings have one precedence.

The inventory binds the selected compiler and its reported Rust sysroot, configured
compiler wrappers, rustdoc, target linkers and runners, and native tool environment
spellings. Explicit runner script files and executable arguments are also bound.
Target candidates are conservatively inventoried without executing inactive tools.
An inactive malformed tool setting stays represented by its configuration bytes;
Cargo decides whether the selected build uses it. Long non-file arguments do not
become an artificial filename-length gate. Parse failures identify the file
without echoing possibly secret configuration values; include cycles, required
missing files and named pipes fail before an expensive build can start.

Replacing a configured wrapper at the same path and with an old mtime changes the
external input key even when workspace bytes and compiler-version strings stay
the same. A real small Cargo fixture then proves that `--run-only` rebuilds and
executes the changed behavior within the same invocation. This work improves the
existing executable-generation handoff; it neither signs arbitrary result JSON
nor enables reuse of completed test results. Wrapper imports, response files,
argument directories, native SDKs and external runtime resources remain explicit
follow-up work.

Each manifest also binds `target/generated` and every `OUT_DIR` reported by
Cargo's build-script messages, including fresh reused outputs. A modified or
missing generated input causes rebuilding within the same invocation; generation
changes during test execution prevent a pass. Custom Cargo targets inside the
checkout use the same input inventory and freshness ownership checks.

## Recovery and build reuse

`--run-only MANIFEST` reads a valid generation without another Cargo invocation.
A missing, old-format, corrupt, stale or changed-executable manifest is a cache
miss: the same runner invocation prepares freshness, executes the normal Cargo
build, rewrites the manifest, and runs its requested test lane. There is one
rebuild attempt, with the actual compiler/test failure returned if it fails.
The model does not need to restart its turn to repair this cache handoff.

The default and `--compile-only` modes still invoke Cargo. Changed input bytes
are compared against the previous generation. Old or unknown timestamps are
corrected with the same helper used by fixed validation slots. A normal edit
newer than the previous completed build keeps its timestamp, so a stage that
already compiled that edit stays fresh. Changed build context or a damaged
executable invalidates Cargo fingerprints across the checkout's target profiles.
The generation runner requires its disposable Cargo target inside the checkout;
the integration slot already supplies that target and owns its writer lease.

Useful commands remain:

```sh
python3 scripts/run-rust-tests.py --compile-only target/verify/rust-test-binaries.json
python3 scripts/run-rust-tests.py --run-only target/verify/rust-test-binaries.json --lane primary
python3 scripts/run-rust-tests.py --run-only target/verify/rust-test-binaries.json --lane analysis
```

Schema 1 is deliberately a miss and is rebuilt automatically. A manifest does
not contain a passing-test assertion and cannot certify an unexecuted test.
Canonical selection, required analysis, test arguments and budgets remain owned
by their existing runner and publication checks.

## Evidence and remaining work

Real small Cargo fixtures exercise schema migration, current-code execution after
an old-timestamp replacement, repair of a corrupted binary, a valid run without
Cargo, and preserving work already compiled by an earlier stage. The old generation
survives Cargo overwriting its original output; mutable-output damage cannot
replace the preserved bytes. Additional checks
cover source changes during compilation, binary changes during execution, missing
inputs, environment/configuration changes, symlinks and named pipes. Real Cargo
fixtures also check old-mtime external dependency replacements, regeneration of
modified build-script outputs and a custom private target. Object reuse avoids
a duplicate copy; busy locks and damaged indexes preserve progress through a
private copy.

One actual checkout capture read 8,687 inputs / 112.3 MB in 3.01 seconds and
produced a 1.67 MB manifest input record. This is a single input-hashing sample,
not build/test or publication performance acceptance. Adding the actual resolved
219 external packages and installed toolchain produced a 3.92 MB record in
10.35 seconds in one capture. This overhead belongs to the operational latency
budget; it is not evidence that either target has been met. Keep the detailed inventory
in its file rather than embedding it in model narrative.

This local handoff is not the final authenticated reusable-result key. The
remaining flags/SDK/wrapper and external-resource closures need complete content
binding. Enforced ownership
outside the integration slot, authenticated node production/adoption,
exact result arguments/selection, partial-node recovery and real source-edited
performance measurements also remain. No completed test result is reused by
this change, and the live pipeline has not been changed.
