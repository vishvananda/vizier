# Client Kernel Spike

Status: implemented

The v1 spike is complete. ABI v2 remains in the active handoff.

## Decision

Use a Rust client kernel compiled to WebAssembly. Keep WebSocket, DOM, timers,
and browser storage in small JavaScript adapters.

The kernel compiles as a native Rust library for the normal browser-free test
suite. Its WASM binding accepts one complete input buffer and returns one JSON
effect batch, so rendering does not make per-object calls across the WASM
boundary.

## Evidence

The implemented `vizier-client-core` uses the production generated Protobuf
messages and bounded server-frame validator. It decodes projected Magic state,
applies sequence and route checks, builds a render model, and produces host
effects in native tests. The same crate compiles for `wasm32-unknown-unknown`
with `wasm-bindgen` 0.2.127.

Current development artifacts are:

| Artifact | Bytes |
|---|---:|
| WASM module | 925,967 |
| WASM module, gzip level 9 | 233,235 |
| JavaScript loader and ABI glue | 13,879 |

Run `node scripts/test-client-wasm.mjs` to measure cold initialization, empty
bulk calls, and the retained protocol transcript on the current machine. The
root gate runs the same transcript through native Rust and WASM. The v1 JSON
format cannot preserve the full `u64` identity domain, so
`client-abi-handoff.md` defines the required v2 replacement and browser handoff.

The first cold WASM target check took 34.82 seconds after dependency download;
incremental checks complete in under a second. The binding tool adds a build
command and no browser runtime framework.

## Comparison

A JavaScript kernel would add a Protobuf generator and runtime, then duplicate
the Rust frame limits, envelope validation, sequence rules, command conversion,
and render-model mapping. Node could test that code without a browser, but the
team would maintain two client protocol implementations.

The Rust kernel reuses `prost`, generated schema types, and the checked frame
validator. Native `cargo test` covers its behavior. Node tests will load the
generated WASM artifact to verify the ABI. The measured compressed artifact
cost leaves room for the remaining turn-based client model.

`vizier-protocol` keeps reflection behind its default `reflection` feature.
The client disables that feature, so Text Format and runtime reflection stay
out of the browser dependency graph. A later schema split will keep private
checkpoint messages out of the generated client module as the boundary schema
work lands.

## Rejected scope

The first client does not own WebSocket or DOM access in Rust. Those APIs would
add browser bindings without reducing protocol duplication. The project will
reconsider a full WASM UI after a measured client workload requires it.
