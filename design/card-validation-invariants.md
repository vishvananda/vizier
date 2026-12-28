# Card validation invariant ownership

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Record coverage before moving work between the
[optimization plan's lanes](card-build-validation-optimization.md).

## Repeated focused packet checks

The [packet union](card-build-validation-optimization.md#packet-union-validation) replaces repeated execution
of identical shared obligations in one normalized cohort. It preserves each
original card's promotion witnesses, independent required cases, exact Rust
tests, set/check contract, canonical-source restoration and cardpack/Oracle
checks. It removes no unique invariant and reuses no result from another
invocation. The full gate remains required after focused validation.

## Engine and extended tests

No engine test, random sweep, sample count, search budget, replay invariant,
privacy boundary or required analysis test has been removed or reduced. Add
bounded required replacements and historical-defect evidence here before moving
any further work to an extended lane.

The engine input owner now includes content/IR and artifact codecs, MTG rules
and state execution, the shared rules model, and the native compliance adapter.
All canonical workspace tests and every required analysis case still execute;
all-target/all-feature compilation also rebuilds their native client and
wire consumers. Version migration changes retain the architecture gate's
registration and contiguous-chain checks. Analysis artifact changes retain all
reconstruction/search invariants. No accepted fixture result or executable is
treated as reusable merely because the changed path has an engine owner.

Foundation core, host/wire/Protobuf interfaces, build configuration and unknown
inputs still expand to full validation. Target-specific Rust on either diff
side expands too. Engine semantics are covered natively; optimized and WASM
behavior remain with the full suite and with each consumer of a new main.

## Hosted service consumers

The server asset, Meta starter-deck and authored puzzle binding checks moved
with the hosted service. It runs them when it takes a new vizier main; no card
integration here depends on them.
