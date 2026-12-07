# Client ABI v2 Handoff

Status: active

The remaining handoff belongs to the browser frontend owner.

The Rust/WASM cleanup keeps the JavaScript-consumed v1 exports in place. The
team should not freeze that JSON contract as a release API. `RenderModel` sends
`u64` handles, offer IDs, decision IDs, and cursors as JSON numbers. JavaScript
loses integer precision above `2^53 - 1`, while the engine permits the full
`u64` range. A rounded viewer handle can select the wrong object or cause the
server to reject a legal action.

The v1 ABI also expands each outbound Protobuf frame into a JSON number array
and serializes the full render model after each input. The current release
module is 925,967 bytes, or 233,235 bytes with gzip level 9. Its JavaScript glue
is 13,879 bytes. On the development machine, the retained native/WASM
transcript processed a 264-byte server frame and produced a 2,788-byte output;
the slowest retained apply took 2.92 ms. These timings diagnose regressions but
do not set release limits.

## v2 contract

The frontend owner and engine owner should adopt one versioned bulk interface
with these properties:

- encode every `u64` as a decimal string or a JavaScript `bigint`;
- return send buffers as `Uint8Array` values outside JSON;
- generate TypeScript declarations for intentions, render state, effects, and
  the persisted session record from the Rust DTOs;
- keep one call into WASM and one result per input;
- retain the v1 methods until the browser switches to v2; and
- run `fixtures/client-kernel/transcript-v1.json` against both ABIs during the
  migration, with normalized integer and binary representations.

Before deleting v1, measure a projection at each negotiated collection bound,
a maximum legal command, persisted pending-input capacity, serialization cost,
and peak WASM memory. Set budgets in the v2 design from those results. The
frontend must store `persist_session`, restore the checkpoint before sending a
resume request, and keep the existing resume-token storage until v2 combines
the two records.

Acceptance requires two browsers to finish the existing Red/Green and Green
mirror games through v2 with viewer handles above `2^53 - 1`. The native and
WASM transcript outputs must match, and a reload during a pending command must
reuse its command ID without reusing its transport sequence.
