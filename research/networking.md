# Frontend/backend and multiplayer networking

## Architecture decision

Use an authoritative Rust server. A client submits intentions; it never submits
state transitions, shuffle results, legal-target lists, timers, or damage
outcomes as facts. One single-writer actor owns each live match and processes a
bounded command queue sequentially. This matches Magic's priority order,
eliminates in-match data races, and makes the committed event stream replayable.

Use HTTPS request/response endpoints for authentication, account/deck CRUD,
matchmaking, cardpack manifests, and replay download. Use secure WebSocket
(`wss`) for live commands, decisions, view snapshots/deltas, acknowledgements,
and presence. RFC 6455 provides ordered frames on one connection, subprotocol
negotiation, Ping/Pong, and Close, but reconnect idempotency and application
revision checks remain Vizier responsibilities.

## Protocol envelopes

Define messages in a language-neutral schema and generate or test Rust and
TypeScript representations from it. Negotiate `vizier.protobuf.v1` as the
production WebSocket subprotocol and use Protobuf Text Format or ProtoJSON for
development diagnostics. Protobuf is a boundary encoding; event/state hashes
use the separately specified canonical domain serialization rather than raw
wire bytes.

Every client command contains:

```text
protocol_version, match_id, connection_id, seat_id,
client_command_id, expected_match_revision, last_event_seq_seen,
decision_id (when answering), command_kind, typed payload
```

Every server message contains:

```text
protocol_version, match_id, ruleset/cardpack IDs, match_revision,
first/last event sequence, correlation command ID, message kind, typed payload
```

Use monotonically increasing `match_revision` and `event_seq`. A
`client_command_id` is unique per account/match and retained in durable command
results. Duplicate delivery returns the original result without re-execution.
Reject a stale `expected_match_revision` with a structured conflict and the
minimum resynchronization point. Do not claim network “exactly once”; implement
at-least-once delivery plus idempotent application.

Protocol enums use stable numeric tags, reserve removed tags forever, ignore
unknown optional fields, and reject unknown required variants. Handshake returns
the supported version range and a typed incompatibility response. Keep ruleset,
cardpack, format-policy, and protocol versions independent.

## Snapshots, deltas, and reconnection

The server emits only player-specific `ViewSnapshot` and `ViewDelta` messages.
A delta contains semantic operations (object entered view, public
characteristic changed, count changed, decision opened/closed), not arbitrary
JSON Patch paths into an unstable object tree.

The server retains a bounded per-match delta window. On reconnect:

1. authenticate a short-lived resume token bound to account, match, seat, and
   device/session;
2. if `last_event_seq_seen` is still retained, replay that viewer's deltas;
3. otherwise create a fresh projected snapshot at the current revision;
4. resend the currently open decision, its legal option schema, and server
   deadline;
5. invalidate or demote the older connection according to the explicit
   single-device policy.

Initial targets: keep at least 2,048 projected events or 10 minutes, create a
durable authoritative snapshot every 100 committed events and at phase/match
boundaries, and allow a 5-minute seat-reconnect grace in casual games. Make
competitive timeout policy a versioned format/tournament setting.

## Hidden information and anti-cheat boundary

Authoritative `GameState` is never serializable through an API handler. The
rules module must implement `project(viewer, knowledge, state) -> PlayerView`;
all live messages, replay views, errors, admin tooling, metrics, and logs consume
that output or a stricter derivative.

- Send hidden-zone counts and opaque view handles, not internal Object IDs.
- Rotate opaque handles when objects enter an unknown/randomized group so a
  client cannot track a known card through a shuffle.
- Track knowledge grants per viewer for face-down exile, searched/revealed
  cards, controlled-player access, and spectators. Revoke them exactly when the
  rules say access ends.
- Generate legal choices server-side, scoped to the deciding player/controller.
  A submitted choice still undergoes authorization and legality validation at
  the current revision.
- Spectator projections are separate, optionally delayed, and never formed by
  merging player feeds. Judge/admin omniscient access is audited and unavailable
  to ordinary match services.
- Never place bearer/resume tokens in URLs or logs. Redact hands, libraries,
  face-down identities, RNG secrets, and complete message bodies from telemetry.

Mindslaver-like effects temporarily delegate game decision authority and
in-game visibility, not account ownership or the right to concede. The protocol
must carry both `acting_account` and `rules_decision_for_player` for audit.

## Flow control and operational limits

Starting limits, to be tuned from load tests:

- inbound WebSocket message: 32 KiB; normal commands should be below 4 KiB;
- outbound delta: 64 KiB; snapshot: 1 MiB, split at semantic boundaries;
- command rate: token bucket of 20/second with burst 40 and a sustained
  300/minute per account/match, plus per-IP connection limits;
- bounded actor mailbox: 256 commands; never unbounded;
- per-connection outbound queue: 256 messages or 2 MiB. Coalesce superseded
  presence/delta messages into a fresh snapshot; close a persistently slow
  consumer rather than grow memory;
- server Ping every 20 seconds; close after 10 further seconds without Pong or
  application activity, while allowing platform-specific tuning;
- command execution budget: warn at 10 ms CPU, abort and quarantine a match at a
  configured hard watchdog rather than blocking a runtime worker indefinitely.

Disable WebSocket per-message compression initially. CCG commands/deltas are
small, compression complicates memory bounds, and mixing attacker-controlled
and secret bytes can create side channels. Measure real payload distributions;
if large snapshots justify compression, use an explicitly negotiated,
independently chunked encoding with decompressed-size limits.

Do not hold a Tokio worker across expensive cardpack compilation, compression,
database I/O, or pathological rules evaluation. Match actors await bounded
durable writes and run CPU-heavy audited work on a separate bounded pool.

## Security controls

Terminate modern TLS (TLS 1.3 where supported), validate `Origin` against an
exact allowlist at every browser WebSocket handshake, require authentication
before upgrade or as the first strictly timed frame, and revalidate session
expiry/revocation during long-lived connections. Cookie authentication requires
SameSite/CSRF defenses; a scoped bearer token in an authorization mechanism is
preferable to a query parameter.

Validate the decoded type, byte/depth/container limits, match membership, seat,
turn/priority, open decision ID, revision, targets, payment, and rate limit for
every message. Treat malformed Protobuf and unknown command tags as protocol
errors.
Use standardized Close codes where applicable, but keep diagnostic details out
of unauthenticated responses.

Log connection lifecycle, auth/authorization failures, rate limits, invalid
messages, revision conflicts, abnormal closes, actor lag, and queue depths with
correlation IDs. Never log auth material or private card data. Alerts should
cover repeated illegal choices, replay attempts, oversized/decompression
failures, and view-projection invariants.

## Durability, sharding, and recovery

The live actor is the only state writer. Append accepted command metadata,
canonical events, RNG transcript references, resulting state hash, and
ruleset/cardpack IDs to a transactional event store. In ranked play, acknowledge
only after the event batch is durable; casual play may offer an explicit lower-
durability mode. Periodic snapshots accelerate recovery but never replace the
event log as evidence.

Shard actors by stable hash of `match_id`. A gateway resolves ownership and
forwards commands; during migration, fencing tokens ensure only the newest actor
lease can append. PostgreSQL can be the durable event/account store; Redis may
help presence and routing but is not match authority. Recovery loads the last
verified snapshot, replays later events, checks every recorded state hash, then
accepts connections.

## Randomness and auditability

Use a cryptographic entropy source to initialize a versioned deterministic PRNG
per match. All random operations go through one rules API that records operation
kind, range/card set commitment, draw position, and result in the private event
stream. Never use hash-map iteration order or ambient randomness.

For competitive audit, publish a server seed commitment before deck secrets are
used and reveal the seed after the match. Optionally combine committed player
nonces with the server secret; define forfeiture/timeout behavior so the last
revealer cannot cheaply bias by aborting. Public replays can verify shuffles
after secrets are allowed to be disclosed, while live opponent projections must
not expose future PRNG state.

## Required network tests

- duplicate, delayed, reordered-across-reconnect, stale-revision, and late
  decision commands;
- disconnect at every point in cast/payment/resolution continuations;
- resume inside a hidden choice and during controlled-player authorization;
- projection noninterference: changing an opponent-only secret cannot change a
  viewer's bytes except permitted counts/commitments;
- unauthorized Origin/account/seat/spectator/admin attempts;
- oversized, deeply nested, malformed, unknown-version, and fuzzed frames;
- slow consumer, mailbox saturation, heartbeat loss, server crash after append
  but before acknowledgement, lease split-brain, and snapshot corruption;
- 2-, 3-, 4-, and team-player turn/APNAP order with players conceding at every
  priority point;
- deterministic replay on all supported CPU targets and across serialization
  round trips.
