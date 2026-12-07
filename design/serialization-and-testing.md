# Serialization and Scenario Testing

Status: normative

## Purpose

Vizier uses one set of versioned Protobuf boundary schemas for snapshots,
events, replays, client messages, and test scenarios. The engine validates each
decoded message into domain types before rules code sees it.

This document also defines the checked-in text scenario format and the test
runner contract.

The concrete fast and scheduled lanes are indexed in
[Conformance Lanes](conformance.md).

`MUST`, `MUST NOT`, `SHOULD`, and `MAY` are normative.

## 1. Format roles

| Format | Use | Semantic authority |
|---|---|---:|
| Rust domain types | Live rules execution | Yes |
| Binary Protobuf | Persistence, replay, and network boundaries | No |
| Protobuf Text Format | Checked-in scenarios and diagnostics | No |
| ProtoJSON | Browser diagnostics and operator tools | No |
| Canonical fact encoding | State and event hashing | Hash contract only |

Generated Protobuf types are boundary DTOs. Decoders validate IDs, enum values,
presence, collection bounds, ordering, capabilities, and pinned versions before
constructing domain values.

The engine MUST NOT derive rules behavior from an unknown field, field name,
text-format spelling, JSON key, or wire order.

## 2. Schema layout

The current schema tree is:

```text
proto/
└── vizier/
    ├── core/v1/core.proto
    ├── mtg/v2/
    │   ├── boundary.proto
    │   ├── event.proto
    │   ├── private.proto
    │   ├── semantic.proto
    │   └── state.proto
    ├── protocol/v1/protocol.proto
    └── test/v1/scenario.proto
```

Each package owns its numeric tags and reserves removed tags. Packages import
smaller packages in this direction:

```text
core <- MTG semantic, state, event, boundary, and private schemas
core + public MTG boundary messages <- protocol
core + protocol <- test
```

The core package MUST NOT import a game package. A schema linter enforces the
dependency direction.

## 3. Protobuf profile

Vizier uses proto3 syntax with these restrictions:

- Each enum reserves zero for an unspecified value. Domain validation rejects
  it unless the field contract gives it meaning.
- Each semantic ID uses a wrapper message. A raw `uint64` cannot stand in for
  several identity domains in generated Rust or TypeScript APIs.
- Required scalar presence uses `optional`, a wrapper message, or `oneof`.
- Rules unions use `oneof`. A string kind plus opaque payload is forbidden.
- Semantic collections use `repeated` fields in declared order. Protobuf `map`
  fields are forbidden in rules, event, snapshot, and hash inputs.
- Integer fields declare signedness and bounds in comments and domain
  validators. Floating point is forbidden in rules messages.
- Byte fields declare exact or maximum lengths. A decoder applies byte and
  allocation limits before domain conversion.
- Messages reserve removed field numbers and names. The repository never
  recycles a released tag.
- Schema comments name the domain type, visibility class, and whether a field
  contributes to canonical hashing.

The decoder rejects an unknown enum value when it can alter behavior. Version
and capability negotiation prevents a peer from sending an unknown required
`oneof` case.

## 4. Canonical hashing

Protobuf permits distinct wire encodings of the same logical message. Field
order, packed form, duplicate singular fields, and unknown fields prevent raw
Protobuf bytes from defining the state hash.

The domain-level canonical encoder:

1. writes the pinned hash-profile version;
2. writes each semantic field in its specified order;
3. uses fixed integer domains and explicit discriminant tags;
4. sorts sets by their semantic ordering rule;
5. preserves sequence order for ordered collections;
6. excludes caches, projections, and transport metadata; and
7. hashes the result with the pinned hash algorithm.

Binary snapshot tests decode, validate, compute the canonical hash, encode,
decode again, and compare domain values plus the hash. They do not require a
third-party Protobuf encoder to produce identical bytes.

Each event-chain step hashes the prior chain value and the complete canonical
event envelope. The enclosing command batch stores the resulting chain head and
the canonical state hash after the atomic command. Reducers do not hash the
complete intermediate state after each event in a multi-event command. The
durable store may retain original Protobuf bytes for audit and signature use.

## 5. Snapshot and replay envelopes

A private snapshot envelope contains:

- schema and codec version;
- full pinned engine, ruleset, cardpack, format, extension, RNG, and hash
  versions;
- event cursor, state revision, and event-chain hash;
- encoded authoritative match state;
- canonical state hash; and
- payload checksum and optional storage compression metadata.

An in-flight checkpoint adds the private transaction, journal, staged events,
continuation, and resume hash. The server stores it in a fenced record and does
not offer it through player or public replay APIs.

A replay file contains a validated starting snapshot or setup descriptor plus
ordered committed batches. A private audit replay may also contain commands,
decision answers, and RNG records. A public replay contains projected batches
for one declared viewer policy.

## 6. Text scenario format

Checked-in scenarios use the Protobuf Text Format representation of
`vizier.test.v1.Scenario`. The test runner loads the generated descriptor set,
parses the file as a dynamic message, and transcodes it into the generated
`Scenario` type.

The scenario schema contains:

```text
header
setup
ordered steps
  command or decision response
  expected transition outcome
  expected private committed events
  expected state facts
  expected viewer facts
final replay assertions
```

Fixture-only setup helpers may use Oracle IDs, exact canonical names, and short
zone declarations. The fixture compiler resolves them through the pinned
cardpack and builds validated authoritative state. Expected commands and events
use the production Protobuf messages.

A scenario cannot patch a private Rust field or bypass state validation. Tests
that need an otherwise unreachable state use a typed fixture capability and
record the relaxed invariant in the scenario header.

## 7. Assertion modes

The runner supports three assertion levels:

1. **Exact event batch.** Compare every private event field, order, parent,
   visibility scope, revision, and event-chain hash.
2. **State facts.** Query typed public test facts such as life, score, region
   contents, object role, current characteristics, priority, or open decision.
3. **Viewer facts.** Compare projected handles, known definitions, counts,
   legal actions, decisions, and redacted events for one viewer.

An omitted assertion means the scenario does not constrain that fact. It does
not mean the engine may omit required behavior. Release conformance cases use
exact events plus state and viewer assertions at the behavior boundary.

The runner reports a path such as
`steps[3].expected.events[1].rune_played.player` and prints the relevant domain
trace. It does not dump hidden state into a failure visible to an untrusted
test client.

## 8. Scenario execution

For each scenario, the runner:

1. resolves the pinned ruleset and content fixture;
2. validates and constructs initial state;
3. records the initial canonical hash;
4. submits each command or decision through the production transition API;
5. compares outcome, events, state facts, and viewer facts;
6. encodes and decodes a private snapshot at each declared checkpoint;
7. production-replays committed events from the initial state;
8. audit-replays recorded commands, answers, and RNG operations; and
9. compares final domain state and hashes across all three executions.

The runner may execute a scenario under checked caches, alternate allocator
seeds, and supported CPU targets. Semantic results must stay equal.

## 9. Schema evolution

Changes fall into these classes:

| Change | Required action |
|---|---|
| Add optional diagnostic field | Add a new tag and compatibility test |
| Add semantic field with old default | Add tag, validator rule, and old fixture |
| Add command or event kind | Add capability/version negotiation and fixtures |
| Remove a pre-release field | Replace the unpublished schema and all consumers |
| Remove a released field | Reserve tag and name; retain a reader or add an upcaster |
| Change field meaning | New field and version; old meaning remains readable |
| Change canonical hash input | New hash-profile version and migration plan |
| Change event semantics | New event schema version or retained engine |

Vizier has not published a protocol or durable match format. The repository
therefore keeps one current schema and does not retain speculative readers or
upcasters. Once a format is released, CI must compare it with a checked-in
descriptor baseline and read every retained snapshot, event, replay, and
scenario version.

## 10. Resource and security checks

Every decoder sets limits for total bytes, nesting, repeated counts, strings,
unknown fields, and allocated output. Domain conversion sets stricter limits
for players, objects, events, effects, decisions, and continuation data.

Malformed-vector suites cover Protobuf decoding, Text Format parsing,
dynamic-to-generated transcoding, domain validation, snapshot loading, and
replay. The fast conformance lane also runs a bounded deterministic mutation
corpus through both public frame decoders. Broader coverage-guided fuzzing is a
scheduled extension of that corpus, not a runtime dependency.

Test fixtures are untrusted input in CI. A fixture cannot select arbitrary file
paths, load a native extension, access the network, or disable decoder bounds.

## 11. Rust and browser toolchain

The Rust build uses:

- `prost` for generated binary messages;
- `prost-build` with the pure-Rust `protox` compiler;
- `prost-reflect` with its Text Format feature for scenario parsing; and
- a generated file-descriptor set checked by compatibility tests.

The normal build requires a Rust toolchain and does not require a system
`protoc`, Homebrew package, or downloaded executable.

The browser client kernel consumes the same schema tree. A JavaScript kernel
uses generated JavaScript or TypeScript bindings. A Rust/WebAssembly kernel uses
a public, reflection-free `prost` crate and generated WASM bindings. The
thin-client WASM spike selects one path before the client schema freezes.

Protocol tests feed the same binary vectors to Rust and the selected client
kernel before the browser becomes a release dependency. If the team selects
WASM, the suite compares native Rust and Node-hosted WASM results. Hand-written
codecs and a parallel JSON network protocol are forbidden.

Generated files stay out of hand-written rules crates. A dedicated protocol
crate exposes generated DTOs, descriptor lookup, bounded decoding, and domain
conversion modules.

## 12. Current executable profile

The executable profile uses `vizier-core`, `vizier-content-magic`, `vizier-rules`,
`vizier-magic`, `vizier-magic-wire`, `vizier-client-protocol`, and the Rust/WASM
client kernel. It fixes these details:

- ChaCha20 is seeded from a private 32-byte key with an explicit stream and
  128-bit word position. Each random event records its domain, result, and word
  positions before and after the operation.
- The reducer, not command code, advances the authoritative RNG. Production
  replay therefore exercises the same RNG precondition and reaches the same
  canonical state hash.
- A private Magic checkpoint contains authoritative hidden state, RNG key,
  staged transaction state, pending decisions, idempotency results, committed
  batches, the initial state, and the event-chain head.
- The checked-in Magic scenarios are parsed through the emitted descriptor set.
  Their runner checks exact semantic events, state and viewer facts,
  rejections, idempotent resend, checkpoint restoration, production replay,
  protocol framing, and terminal results.
- Public client messages contain viewer projections and opaque handles only.
  Private checkpoints, events, RNG state, and test schemas are unreachable from
  the player protocol graph.
