import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import { dirname, join, resolve } from "node:path";

const here = dirname(fileURLToPath(import.meta.url));
const packageDirectory = process.env.VIZIER_WASM_PACKAGE
  ? resolve(process.env.VIZIER_WASM_PACKAGE)
  : join(here, "../target/client-wasm");
const { initSync, WasmClientKernel } = await import(
  pathToFileURL(join(packageDirectory, "vizier_client_core.js"))
);
const wasm = readFileSync(join(packageDirectory, "vizier_client_core_bg.wasm"));
const initializationStarted = performance.now();
initSync({ module: wasm });
const initializationMilliseconds = performance.now() - initializationStarted;

const kernel = new WasmClientKernel(
  new Uint8Array(16).fill(42),
  new Uint8Array(16).fill(7),
  new Uint8Array(8).fill(3),
);
assert.equal(kernel.supports_command_receipts(), true);
assert.equal(kernel.supports_whole_payment(), true);
assert.equal(typeof kernel.apply_recipient_action, "function");
const started = JSON.parse(kernel.start());
assert.equal(started.model.connection, "connecting");
assert.deepEqual(
  started.effects.map((effect) => effect.kind),
  ["send", "persist_session"],
);

const closed = JSON.parse(kernel.transport_closed());
assert.equal(closed.model.connection, "reconnecting");
assert.deepEqual(closed.effects.map((effect) => effect.kind), ["reconnect", "render"]);

const boundaryStarted = performance.now();
for (let index = 0; index < 1_000; index += 1) kernel.transport_closed();
const boundaryMicroseconds = (performance.now() - boundaryStarted) * 1_000 / 1_000;

const transcript = JSON.parse(
  readFileSync(join(here, "../fixtures/client-kernel/transcript-v1.json"), "utf8"),
);
const transcriptKernel = new WasmClientKernel(
  fromHex(transcript.match_id),
  fromHex(transcript.connection_id),
  fromHex(transcript.command_nonce),
);
let largestFrameBytes = 0;
let largestOutputBytes = 0;
let longestApplyMilliseconds = 0;
for (const step of transcript.steps) {
  const applyStarted = performance.now();
  let actual;
  if (step.operation === "start") {
    actual = JSON.parse(transcriptKernel.start());
  } else if (step.operation === "server_frame") {
    const frame = fromHex(step.input);
    largestFrameBytes = Math.max(largestFrameBytes, frame.length);
    const json = transcriptKernel.ingest_server_frame(frame);
    largestOutputBytes = Math.max(largestOutputBytes, json.length);
    actual = JSON.parse(json);
  } else if (step.operation === "server_frame_error") {
    const frame = fromHex(step.input);
    assert.throws(
      () => transcriptKernel.ingest_server_frame(frame),
      (error) => String(error) === step.expected_error,
    );
    continue;
  } else if (step.operation === "intent") {
    const json = transcriptKernel.apply_intent(step.input);
    largestOutputBytes = Math.max(largestOutputBytes, json.length);
    actual = JSON.parse(json);
  } else if (step.operation === "transport_closed") {
    actual = JSON.parse(transcriptKernel.transport_closed());
  } else {
    throw new Error(`Unknown transcript operation: ${step.operation}`);
  }
  longestApplyMilliseconds = Math.max(
    longestApplyMilliseconds,
    performance.now() - applyStarted,
  );
  assert.deepEqual(actual, step.expected, step.operation);
}
transcriptKernel.free();

// Optional immutable native expectations for the single-view decoder. The
// generator consumes a real root exported by the game-core payment fixture.
if (process.argv[2]) {
  const view = JSON.parse(readFileSync(process.argv[2], "utf8"));
  const recipient = process.argv[3] ? recipientContext(process.argv[3], process.argv[4]) : null;
  let client = new WasmClientKernel(new Uint8Array(view.match_id),
    new Uint8Array(view.connection_id), new Uint8Array(view.command_nonce));
  client.enable_player_view();
  for (const step of view.steps) {
    if (step.operation === "restore") {
      assert.equal(client.checkpoint_json(), step.input);
      client.free();
      client = WasmClientKernel.restore(new Uint8Array(view.match_id),
        new Uint8Array(view.connection_id), step.input, new Uint8Array(view.command_nonce));
      assert.equal(client.checkpoint_json(), step.expected_checkpoint);
      continue;
    }
    if (step.operation === "text_error") {
      assert.throws(() => client.apply_player_view_text(step.delivery, step.epoch, new Uint8Array(step.input)),
        error => String(error) === step.expected_error);
      continue;
    }
    if (step.operation === "server_frame_error") {
      assert.throws(() => client.ingest_server_frame(new Uint8Array(step.input)),
        error => String(error) === step.expected_error);
      assert.equal(client.checkpoint_json(), step.expected_checkpoint);
      continue;
    }
    let text = new Uint8Array(step.input ?? []);
    if (step.operation === "text" && recipient) {
      const started = performance.now();
      text = recipient.text(BigInt(step.epoch));
      assert.deepEqual(JSON.parse(new TextDecoder().decode(text)), JSON.parse(new TextDecoder().decode(new Uint8Array(step.input))));
      console.log(`same-view WASM text format ${ (performance.now() - started).toFixed(3) } ms`);
    }
    const output = step.operation === "start" ? client.start()
      : step.operation === "server_frame" ? client.ingest_server_frame(new Uint8Array(step.input))
      : step.operation === "text" ? client.apply_player_view_text(step.delivery, step.epoch, text)
      : step.operation === "transport_closed" ? client.transport_closed()
      : client.apply_intent(step.input);
    const result = JSON.parse(output);
    assert.deepEqual(result, step.expected, `PlayerView ${step.operation}`);
    for (const effect of result.effects) if (effect.kind === "accepted_player_view") recipient?.load(new Uint8Array(effect.bytes));
  }
  client.free();
  console.log(`PlayerView WASM/native decoder parity passed: ${view.steps.length} steps`);
}

function recipientContext(modulePath, packPath) {
  if (!packPath) throw new Error("recipient module requires cardpack path");
  const module = new WebAssembly.Module(readFileSync(modulePath));
  assert.deepEqual(WebAssembly.Module.imports(module), [{ module: "vizier_host", name: "now_ms", kind: "function" }]);
  const api = new WebAssembly.Instance(module, { vizier_host: { now_ms: () => performance.now() } }).exports;
  assert.equal(api.vizier_recipient_abi_version(), 8);
  const write = bytes => {
    const pointer = api.vizier_recipient_input_resize(bytes.length);
    assert.notEqual(pointer, 0);
    new Uint8Array(api.memory.buffer, pointer, bytes.length).set(bytes);
  };
  write(readFileSync(packPath)); assert.equal(api.vizier_recipient_set_cardpack(), 0);
  return {
    load: bytes => { write(bytes); assert.equal(api.vizier_recipient_load_player_view(), 0); },
    text: epoch => {
      assert.equal(api.vizier_recipient_render_text(epoch), 0);
      return new Uint8Array(api.memory.buffer, api.vizier_recipient_output_pointer(), api.vizier_recipient_output_length()).slice();
    },
  };
}

console.log(
  `WASM client ABI passed; cold init ${initializationMilliseconds.toFixed(2)} ms; ` +
  `bulk output boundary ${boundaryMicroseconds.toFixed(2)} µs/call; ` +
  `retained frame ${largestFrameBytes} B; output ${largestOutputBytes} B; ` +
  `slowest retained apply ${longestApplyMilliseconds.toFixed(2)} ms`,
);

function fromHex(value) {
  assert.match(value, /^(?:[0-9a-f]{2})*$/);
  return Uint8Array.from(value.match(/../g) ?? [], (byte) => Number.parseInt(byte, 16));
}
