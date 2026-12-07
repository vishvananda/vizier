import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { performance } from "node:perf_hooks";

if (process.argv.length !== 4) {
  throw new Error("usage: node scripts/bench-recipient-root-load.mjs MODULE FIXTURE_DIRECTORY");
}

const module = new WebAssembly.Module(readFileSync(process.argv[2]));
const fixture = (name) => readFileSync(join(process.argv[3], name));
const checkpoint = fixture("checkpoint.pb");
const playerView = fixture("player-view.pb");
const api = new WebAssembly.Instance(module, {
  vizier_host: { now_ms: () => performance.now() },
}).exports;
assert.equal(api.vizier_recipient_abi_version(), 8);

function write(bytes) {
  const pointer = api.vizier_recipient_input_resize(bytes.length);
  assert.notEqual(pointer, 0);
  new Uint8Array(api.memory.buffer, pointer, bytes.length).set(bytes);
}

write(fixture("cardpack.vzc"));
assert.equal(api.vizier_recipient_set_cardpack(), 0);

function load(bytes, operation) {
  write(bytes);
  const started = performance.now();
  const status = operation();
  const elapsed = performance.now() - started;
  assert.equal(status, 0);
  return elapsed;
}

for (let index = 0; index < 6; index++) {
  if (index % 2 === 0) load(checkpoint, () => api.vizier_recipient_load_checkpoint());
  else load(playerView, () => api.vizier_recipient_load_player_view());
}

const rootMemoryBytes = api.memory.buffer.byteLength;
const legacy = [];
const view = [];
for (let index = 0; index < 101; index++) {
  if (index % 2 === 0) {
    legacy.push(load(checkpoint, () => api.vizier_recipient_load_checkpoint()));
    view.push(load(playerView, () => api.vizier_recipient_load_player_view()));
  } else {
    view.push(load(playerView, () => api.vizier_recipient_load_player_view()));
    legacy.push(load(checkpoint, () => api.vizier_recipient_load_checkpoint()));
  }
}

function percentile(samples, fraction) {
  const ordered = samples.toSorted((left, right) => left - right);
  return Math.round(ordered[Math.floor((ordered.length - 1) * fraction)] * 100) / 100;
}

console.log(JSON.stringify({
  samples: legacy.length,
  legacy_checkpoint_bytes: checkpoint.length,
  player_view_bytes: playerView.length,
  root_feature_bytes: fixture("player-view-features.bin").length,
  legacy_load_p50_ms: percentile(legacy, 0.5),
  legacy_load_p95_ms: percentile(legacy, 0.95),
  view_load_p50_ms: percentile(view, 0.5),
  view_load_p95_ms: percentile(view, 0.95),
  root_memory_bytes: rootMemoryBytes,
  post_load_memory_bytes: api.memory.buffer.byteLength,
}));
