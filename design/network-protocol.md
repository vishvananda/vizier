# Client Network Protocol

Status: normative

## Purpose

This document fixes the first client/server message contract for a Vizier
match. Transport, authentication, durable execution, and game rules remain
separate layers. The protocol carries intentions into a match actor and carries
one viewer's projection out.

`MUST`, `MUST NOT`, `SHOULD`, and `MAY` are normative.

## 1. Trust boundary

The server is authoritative. A client submits a typed command or decision
answer. It never submits a state mutation, random result, legal-option set,
timer result, trigger ordering result, or derived characteristic as fact.

No client message contains a private snapshot or committed private event. No
server player message contains an authoritative `ObjectId`, an opponent-only
definition, an RNG key or cursor, a private continuation, or an extension
record that has not passed its projection policy.

The projection layer produces `ViewSnapshot`, `ViewDelta`, and
`DecisionRequest` values before protocol encoding. A handler cannot serialize
`MatchState`, `MagicState`, or the private event log.

## 2. Transport and framing

Live play uses one binary Protobuf message per secure WebSocket frame. The
subprotocol token is `vizier.protobuf.v1`. HTTPS carries authentication,
cardpack download, deck management, matchmaking, and replay export.

The message schema does not depend on WebSocket. Recorded protocol tests and a
future non-WebSocket trusted gateway use the same encoded envelopes.

Version 1 starts with these limits:

| Resource | Limit |
|---|---:|
| Inbound frame | 32 KiB |
| Normal command target | 4 KiB |
| Outbound delta | 64 KiB |
| Outbound snapshot | 1 MiB |
| Actor mailbox | 256 admitted inputs |
| Connection output queue | 256 messages or 2 MiB |
| Retained projected events | at least 2,048 or 10 minutes |

The decoder checks the frame bound before Protobuf allocation and checks
nesting, strings, byte fields, and repeated counts during domain conversion.
Per-message WebSocket compression is disabled in version 1. A later chunked
snapshot codec requires explicit negotiation and an independent decompressed
size limit.

WebSocket Ping/Pong detects a dead transport; application acknowledgments
advance replay retention and prove that a projection was applied. Neither is a
game command.

## 3. Envelope identity and ordering

Every envelope carries:

- protocol major and minor version;
- match ID;
- connection ID;
- a monotonically increasing message sequence in that direction; and
- one typed `oneof` payload.

A command or decision additionally carries the authenticated actor, rules
player, client command ID, base state revision, and last applied projected event
sequence. The gateway derives actor identity from authentication and rejects a
payload that claims another actor.

Server state-bearing messages carry the resulting state revision and projected
event interval. A command-correlated message carries the client command ID.
Event sequences order semantic match changes; server message sequences order
delivery, including messages with no event.

The client applies server envelopes in `server_message_seq` order. It ignores an
exact duplicate already acknowledged, rejects a conflicting duplicate, and
requests resume on a gap. A new connection starts a new message-sequence epoch;
the resume request names the old acknowledged cursor.

Protobuf field order and bytes do not define any game hash. State and event
hashes use the canonical domain encoding.

## 4. Version and content negotiation

`ClientHello` offers a supported protocol range and capabilities. It also names
the ruleset, cardpack, format-policy, and ordered extension hashes already
available locally. The server answers with `ServerWelcome` containing:

- the selected protocol version;
- engine build and hash-profile version;
- ruleset ID and content hash;
- cardpack ID and content hash;
- format-policy ID and content hash;
- the ordered extension manifest IDs and hashes;
- selected protocol capabilities and limits; and
- a short-lived resume token bound to account, match, seat, and session.

Ruleset, cardpack, format, extension, and protocol versions are independent. A
client missing immutable content receives a typed incompatibility with the
content manifest location; the live socket does not stream arbitrary rule
modules.

Major versions are incompatible. A minor version may add optional fields or a
negotiated capability. The receiver ignores unknown optional fields but rejects
an unknown required `oneof` case, enum value, capability, or game payload.

## 5. Connection state machine

```text
TransportOpen
  -> AwaitHello
  -> Bootstrapping
  -> Active
  -> Draining
  -> Closed

AwaitHello -> Closed          invalid auth, origin, version, or timeout
Bootstrapping -> Active       welcome and snapshot/resume stream acknowledged
Active -> Draining            replacement connection or slow-consumer close
Active -> Closed              transport loss; match and seat remain server-side
```

An authenticated connection is bound to one account, match, seat, and viewer
policy. A player-control effect can change `rules_player` and decision
authority; it does not change the authenticated account or grant account-level
actions such as concession.

Only one connection per account/seat is primary by default. A successful resume
demotes the old connection before the new connection receives new deltas. This
policy is server configuration, not a Magic rule.

## 6. Bootstrap and projection messages

After `ServerWelcome`, the server sends either:

1. a fresh `ViewSnapshot` at the current committed revision; or
2. `ResumeResult(DELTA_REPLAY)` followed by every retained projected delta after
   the acknowledged cursor.

A snapshot contains only viewer handles, visible definitions and
characteristics, public identities, zone counts or permitted contents, turn and
priority facts, legal-action summaries, and the current terminal result. It
sets a projection epoch. Handles from an older epoch are invalid.

A delta is one atomic command's projected semantic operations where size
permits. It names its base and resulting revision and first and last projected
event sequence. Operations describe facts such as a handle entering or leaving
a view, a visible characteristic changing, a hidden-zone count changing, a
decision opening or closing, and the game ending. They are not field paths.

The client acknowledges the highest contiguous server message, revision, and
projected event sequence it has applied. The server does not infer application
from TCP delivery.

## 7. Command lifecycle

The network lifecycle is distinct from the rules transition:

```text
Command submitted
  -> CommandReceived
  -> CommandRejected
  -> CommandCommitted

Command submitted
  -> CommandReceived
  -> DecisionRequest
  -> Decision submitted
  -> CommandCommitted
```

`CommandReceived` means the actor admitted the envelope and established the
idempotency key. It is optional for commands completed in the same response
flush. It does not mean the command is legal or durable.

`CommandRejected` includes a stable player-safe code, the command ID, current
revision, and minimum resume cursor when resynchronization is needed. It never
includes a private trace or a fact learned only while evaluating hidden state.

`CommandCommitted` identifies the command, revision, and projected event range.
The corresponding `ViewDelta` may share the envelope or immediately follow it.
Ranked service policy sends it only after the private event batch and
idempotency record are durable.

Clients MAY retry a command after transport loss with the same command ID and
identical payload. They MUST NOT assign the same ID to a different payload.
The server returns the stored rejection, pending decision, or commit without
executing it again.

## 8. Decisions

A `DecisionRequest` names:

- the parent client command ID;
- a server decision ID;
- the rules player who is the subject;
- the authenticated actor/player with authority to answer;
- a typed option schema and legal option values;
- the unchanged committed base revision;
- a server deadline or explicit absence of one; and
- projection-safe context required to render the choice.

The request does not expose the private continuation or staged events. The
client returns a typed `DecisionResponse` under the parent command ID. Resume
revalidates match, command, decision, actor, authority, revision, cardinality,
and current legality.

An invalid or late answer rejects only that answer while the parent command
remains suspended, unless a pinned timeout policy submits a separate policy
choice. Reconnect resends the same open decision; it does not open a second
continuation.

## 9. Reconnect and resume

`ResumeRequest` contains a single-use resume token plus the last contiguous
server message, revision, projected event sequence, and projection epoch the
client applied.

The server authenticates and consumes or rotates the token before choosing one
of these results:

| Result | Meaning |
|---|---|
| `DELTA_REPLAY` | The cursor is retained; replay later deltas in order |
| `SNAPSHOT` | The cursor expired or epoch changed; send a fresh snapshot |
| `MATCH_ENDED` | Send final projection and terminal result |
| `REJECTED` | Token, account, seat, match, or protocol binding failed |

After deltas or snapshot, the server resends any open projected decision. A
client may then safely resend an unacknowledged command ID. The idempotency
store, not the reconnect cursor, prevents duplicate execution.

Resume tokens are bearer secrets. They never appear in URLs, logs, close
reasons, metrics labels, or game replays. Tokens expire and are rotated after a
successful resume.

## 10. Backpressure and failure handling

Inbound commands pass authentication, rate limits, frame limits, schema
validation, and the bounded actor mailbox before receiving `CommandReceived`.
Mailbox saturation returns a retryable transport error without creating an
idempotency record.

The output queue coalesces superseded presence and unacknowledged deltas into a
fresh snapshot only at a committed boundary. It never drops a decision,
terminal result, or command result. A persistently slow consumer is closed with
a resumable application close code before memory bounds are exceeded.

Protocol failures use stable categories:

- `MALFORMED`: invalid Protobuf, missing required semantic field, or bound;
- `INCOMPATIBLE`: protocol, content, ruleset, or capability mismatch;
- `UNAUTHORIZED`: account, match, seat, actor, or decision authority;
- `CONFLICT`: stale revision, message gap, command payload mismatch;
- `RATE_LIMITED`: token bucket or mailbox admission failure; and
- `INTERNAL`: redacted server fault with an operator correlation ID.

Player errors and privileged judge/operator diagnostics are different message
types and authorization paths. An operator trace is never attached to a player
envelope.

## 11. Transcript

The following transcript crosses a decision and a transport loss. `S#` and
`C#` are directional message sequences; revisions and event sequences name
committed match state.

```text
C1 ClientHello(protocol 1.x, content hashes, capabilities)
S1 ServerWelcome(protocol 1.0, pinned content tuple, resume token R1)
S2 ToyViewSnapshot(revision 0, next event 1, projection epoch E1)
C2 Ack(S2, revision 0, event 0)

C3 Command(command 1, base revision 0, DrawRune)
S3 CommandReceived(command 1)
S4 ToyViewDelta(command 1, revision 0 -> 1, event 1, own hidden draw)
C4 Ack(S4, revision 1, event 1)

C5 Command(command 2, base revision 1, PlayRune(handle H10))
S5 CommandReceived(command 2)
S6 DecisionRequest(command 2, decision 1, GainTwo | DrainOpponent)
-- transport closes; the private command checkpoint remains suspended --

C1' ResumeRequest(R1, last applied S4, revision 1, event 1, epoch E1)
S1' ServerWelcome(new connection, resume token R2)
S2' ResumeResult(DELTA_REPLAY, no missing committed delta)
S3' DecisionRequest(command 2, same decision 1 and authority)
C2' DecisionResponse(command 2, decision 1, GainTwo)
S4' ToyViewDelta(command 2, revision 1 -> 2, events 2..3)
C3' Ack(S4', revision 2, event 3)
```

If event 1 had fallen outside retention, `S2'` would select `SNAPSHOT` and the
server would send a new projection epoch before resending decision 1.

## 12. Conformance tests

The protocol suite must cover:

- duplicate IDs with equal and conflicting payloads;
- stale revisions and delayed or reordered inputs across reconnect;
- disconnect at each decision and internal-yield boundary;
- resume in a hidden choice and under delegated decision authority;
- retained-delta replay and snapshot fallback;
- projection noninterference when only an opponent secret changes;
- unauthorized account, seat, spectator, and operator requests;
- unknown versions/capabilities, malformed and oversized frames;
- output queue saturation and heartbeat loss; and
- actor recovery after durable append but before client acknowledgment.

Recorded tests encode the same Protobuf messages used over WSS. They compare
semantic envelopes and projected bytes, then replay the underlying private
events separately. Transport tests add TLS, Origin, WebSocket, heartbeat, and
close-code behavior around that message suite.
