# Pre-Implementation Design Checklist

Status: active

This checklist names the contracts Vizier should settle before each part of the
first vertical slice. It does not freeze Rust layout, database tuning, or cache
implementation.

## 1. Commands, events, and transactions

- [x] Define the first `Command`, `Decision`, `EventProposal`, `CommittedEvent`,
      `TransitionResult`, and typed error messages.
- [x] Make command execution emit event proposals and apply committed events
      through the canonical reducer. Specify whether any provisional state may
      change before an event exists.
- [x] Define atomic command boundaries, simultaneous events, nested events,
      rollback, trigger observation points, and last-known-information capture.
- [x] Decide how a player decision suspends durable work. Specify which staged
      events, transaction journal entries, RNG positions, and continuations a
      snapshot retains.
- [x] Add one complete trace from command validation through replay and two
      viewer projections.

Deliverable: `design/transition-model.md` plus executable golden cases.

## 2. Protobuf serialization and text fixtures

- [x] Define versioned Protobuf packages for core identities, Magic commands,
      decisions, committed events, private snapshots, projected snapshots,
      deltas, replay files, errors, and test scenarios.
- [x] Use explicit numeric tags and reserve removed tags. Avoid Protobuf maps
      when iteration order can affect rules, hashes, or event order.
- [x] Decode generated messages into validated domain types. Generated
      Protobuf structs must not become the in-memory rules model.
- [x] Keep canonical state hashing independent of Protobuf wire bytes.
      Protobuf permits more than one valid byte encoding for the same message.
- [x] Use Protobuf Text Format for checked-in scenario fixtures. A
      `Scenario` message should contain setup, commands or decisions, expected
      committed events, state assertions, and viewer assertions.
- [x] Let the fixture setup use exact Oracle IDs and concise zone/card helpers.
      The fixture compiler resolves them to typed IDs before engine execution.
- [x] Support exact event-stream assertions by default and focused fact
      assertions where a full snapshot would obscure the behavior under test.
- [ ] Publish binary and text-format test vectors for schema evolution,
      unknown fields, malformed inputs, bounds, snapshots, and replay.
- [x] Prototype the Rust Protobuf toolchain before adopting Text Format so CI,
      formatting, source locations, and generated TypeScript support are known.

Deliverable: `design/serialization-and-testing.md`, initial `.proto` files, and
one replayable `.textproto` scenario.

## 3. Client network protocol

- [x] Separate transport from messages. Start with binary Protobuf frames over
      WSS and reuse the messages for recorded protocol tests.
- [x] Define a versioned envelope containing protocol version, message kind,
      match ID, client command ID, base revision, event sequence, and payload.
- [x] Specify handshake and content negotiation for ruleset, cardpack, format,
      protocol version, compression, and client capabilities.
- [x] Define the command lifecycle: submitted, rejected, accepted, committed,
      and acknowledged. State when the server may retry each stage.
- [x] Define bootstrap snapshot, event/delta batch, decision request, decision
      response, acknowledgment, resume request, snapshot fallback, and terminal
      result messages.
- [x] Specify idempotency, ordering, stale revisions, reconnect windows,
      backpressure, message limits, slow clients, and duplicate delivery.
- [x] Give each viewer projected handles and payloads. Network messages must not
      contain authoritative object IDs, private events, or future RNG state.
- [x] Define redacted player errors and privileged judge or operator messages
      as different schemas.

Deliverable: `design/network-protocol.md` with a connect, play, decision,
disconnect, and resume transcript.

## 4. Rules queries and effect IR

- [x] Define the typed query API for permissions, restrictions, costs, targets,
      controller, characteristics, visibility, and terminal conditions.
- [x] Define query context, contributor traces, dependency tracking, recursion
      handling, and uncached reference evaluation.
- [x] Freeze effect IR version 0: value types, selectors, costs, targets,
      branches, iteration, event proposals, decisions, suspension, and captures.
- [x] Define verifier rules and deterministic work charging for each operation.
- [x] Define native mechanic operations by typed signature and capability.
      Native handlers should represent reusable rules, not individual cards.
- [x] Compile and inspect three reference abilities: a targeted spell, a
      triggered ability, and a replacement effect.

Deliverables: `design/rules-queries.md` and `design/effect-ir.md`.

## 5. Oracle-to-behavior compiler

- [x] Make the production importer the only route for official and custom card
      source. The first Magic card subset must use it.
- [x] Parse Scryfall characteristics and face/layout fields without consulting
      Oracle prose for facts already present as structured data.
- [x] Define an Oracle grammar for ability boundaries, activated costs,
      triggers, intervening conditions, replacements, targets, durations,
      quantities, references, and keyword parameters.
- [x] Lower parsed clauses into typed semantic AST nodes, then into verified IR
      or a registered native mechanic operation.
- [ ] Give each implemented mechanic a compiler package containing its syntax
      forms, AST nodes, lowering rule, required capability, and conformance
      fixtures. Adding the package should unlock all matching cards on the next
      corpus build.
- [ ] Resolve self-reference, linked abilities, named tokens, faces, and card
      references to IDs during compilation.
- [x] Fail closed on ambiguity. Store a reason at clause and card level; never
      choose the closest template or omit an unknown sentence.
- [ ] Permit versioned typed annotations for the small Oracle tail that needs
      facts the text and source fields do not encode. Keep annotations visible
      in semantic diffs.
- [x] Report coverage by Oracle ID, ability, syntax form, mechanic capability,
      layout, and unsupported reason.
- [ ] Require `Verified` cards to have a complete parse or reviewed native
      lowering plus state-transition and interaction fixtures.

Target property: once Vizier implements every rule capability and syntax form
used by a card, the corpus build admits that card without card-specific Rust or
a card-name whitelist.

Deliverable: `design/oracle-compiler.md` with a corpus coverage schema and a
small source-to-IR example set.

## 6. Vertical slice and growth order

- [x] Build a tiny non-Magic game first to prove typed commands, events,
      decisions, Protobuf serialization, text fixtures, replay, hashing, and
      viewer projection without importing Magic concepts into the kernel.
- [x] Import a small Magic pack through the production Oracle compiler: basic
      lands, vanilla creatures, a targeted damage spell, a pump spell, a
      counterspell, and one simple triggered permanent.
- [x] Support two-player setup, draw, land play, mana, casting, targeting,
      priority, stack resolution, damage, state-based actions, and loss.
- [x] Run the same scripted game through direct execution, binary replay,
      text-format fixtures, network disconnect/resume, and both player views.
- [ ] Expand by mechanic families and dependency frequency. Each new rule or IR
      operation should increase corpus coverage and add interaction fixtures.
- [ ] Track card coverage as a release artifact from the first Magic slice.

Exit gate: the server imports the selected Oracle cards, completes a scripted
game over the client protocol, resumes at each decision boundary, and reproduces
the same committed events and canonical state hashes from replay.

## Decisions that can wait

- Exact arena packing and small-vector capacities.
- Cache and index implementation beyond complete reference evaluators.
- PostgreSQL table partitioning and snapshot frequency.
- WebAssembly runtime selection until executable user modules enter scope.
- Full browser UI architecture beyond the protocol test client.
- Optimization of the Oracle parser before coverage measurements identify the
  frequent unsupported forms.
