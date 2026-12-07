# Command, Event, and Transaction Model

Status: normative

## Purpose

This document defines how Vizier turns an authenticated intention into durable
events and authoritative state. It fixes the mutation, suspension, replay, and
visibility contracts used by every game module.

`MUST`, `MUST NOT`, `SHOULD`, and `MAY` are normative.

## 1. Transition ownership

The match actor owns one state and processes one transition at a time. Rules
code may query state and propose events. The canonical reducer owns mutation.

```text
command or decision response
    -> envelope validation
    -> rules legality validation
    -> private transaction
    -> event proposal
    -> replacement and prevention
    -> committed event value
    -> canonical reducer on private working state
    -> triggers and boundary work
    -> atomic event-batch commit
    -> viewer projections
```

No production command handler may write a state field, arena, RNG cursor, event
sequence, visibility grant, or extension record through private access. It must
request the change with a typed event proposal.

The reducer applies a committed event to the transaction's working state as
soon as replacement processing finishes. This lets later instructions observe
earlier changes in the same command. The actor withholds the event batch and all
general state projections until the transaction commits.

The transaction uses an undo journal. It does not clone the full match state.

## 2. Transition inputs and outcomes

```rust
struct CommandEnvelope<C> {
    match_id: MatchId,
    command_id: ClientCommandId,
    actor: ActorId,
    player: PlayerId,
    base_revision: StateRevision,
    payload: C,
}

struct DecisionEnvelope<A> {
    match_id: MatchId,
    command_id: ClientCommandId,
    decision_id: DecisionId,
    actor: ActorId,
    player: PlayerId,
    base_revision: StateRevision,
    answer: A,
}

enum TransitionOutcome {
    Rejected(CommandRejection),
    Suspended(PendingDecision),
    Yielded(InternalContinuation),
    Committed(CommittedBatch),
    Faulted(EngineFault),
}
```

`ActorId` belongs to authentication and never substitutes for `PlayerId`.
Decision-authority rules map the authenticated actor and player to the player
whose choice the rules request.

The server rejects an envelope before opening a transaction when its match,
actor, command ID, revision, protocol version, or payload fails validation. A
rejection does not advance the revision, RNG, event sequence, or state hash.

## 3. Command lifecycle

A client command moves through these states:

```text
Received -> Rejected
Received -> Running -> Suspended -> Running
Received -> Running -> Yielded -> Running
Received -> Running -> Committed
Received -> Running -> Faulted
```

- `Received` means the actor accepted the network envelope for processing.
- `Running` means the match actor owns a private transaction for the command.
- `Suspended` means rules execution needs a player decision.
- `Yielded` means the actor reached a deterministic work-slice boundary and can
  resume without client input.
- `Committed` means the durable store accepted the command result, event batch,
  final hash, and idempotency record.
- `Faulted` means the engine cannot prove a legal result from the current
  transition.

`Accepted` is a network acknowledgment, not a rules-state transition. The
protocol may send it after admission when execution will take long enough to
warrant a separate acknowledgment.

The server keys idempotency by `(match_id, actor_id, command_id)`. A repeated
command with the same payload hash returns its prior rejection, pending
decision, or committed result. A repeated ID with a different payload hash is
a protocol violation.

## 4. Validation order

The actor validates a command in this order:

1. message size, schema, and stable tags;
2. match and pinned protocol/ruleset versions;
3. authenticated actor, seat, player, and decision authority;
4. command ID and payload hash;
5. base revision and current execution state;
6. priority, turn ownership, and command kind;
7. declared modes, targets, values, divisions, and payment proposal; and
8. complete rules legality against the same base revision.

Validation may return legal options but MUST NOT reveal a random result or a
hidden fact that the command can later reject. Commands that need such a fact
open a transaction and expose it through a committed event or typed decision.

Decision responses repeat schema, authority, revision, identity, cardinality,
and legality validation. The resolver does not trust an option list sent to a
client before a reconnect or intervening policy action.

## 5. Transaction state

```rust
struct TransactionState<C, E> {
    command: CommandEnvelope<C>,
    base_revision: StateRevision,
    base_event_seq: EventSeq,
    base_event_chain_hash: ContentHash,
    undo: UndoJournal,
    staged_events: Vec<E>,
    proposal_stack: Vec<EventProposalFrame>,
    consumed_replacements: ConsumedReplacementSet,
    rng_checkpoint: RngCheckpoint,
    information_barrier: Option<InformationBarrier>,
    continuation: RulesContinuation,
}
```

The journal records typed inverse mutations in reducer order. Rollback applies
them in reverse order and restores allocator, RNG, event-sequence, cache epoch,
and worklist checkpoints.

The actor may persist an encrypted in-flight checkpoint while a transaction
waits for a decision or an internal work slice. That checkpoint contains the
private working state, journal, staged events, continuation, and pinned
versions. It is not a committed match snapshot and no normal viewer may request
it.

The committed revision and public state hash remain at the base values until
the transaction commits. The in-flight checkpoint carries a separate resume
hash over its complete private contents.

## 6. Event proposal pipeline

An `EventProposal` describes an intended rule action before replacement and
prevention effects decide the final action.

```rust
struct EventProposal {
    proposal_id: ProposalId,
    kind: EventKind,
    source: Option<ObjectReference>,
    cause: CauseRef,
    controller: Option<PlayerId>,
    affected: AffectedSet,
    payload: ProposalPayload,
    context: RuleContext,
    consumed: ConsumedReplacementSet,
}
```

The pipeline performs these steps:

1. validate the proposal's typed payload and source authority;
2. collect all replacement and prevention candidates;
3. apply required priority classes;
4. request the rule-designated player's choice when candidates compete;
5. apply one selected replacement and mark its instance consumed;
6. recompute candidates against the changed proposal;
7. repeat until no candidate applies; and
8. construct one typed committed event for the reducer.

An effect may apply once to one proposal when the pinned rules say so. Nested
events receive distinct proposal IDs and record the parent proposal or event as
their cause.

The proposal pipeline may suspend at a choice. Its continuation stores the
candidate set only for diagnostics; resume recomputes and validates candidates
from authoritative working state.

## 7. Committed events

```rust
struct EventEnvelope<E> {
    seq: EventSeq,
    parent: Option<EventSeq>,
    source: Option<ObjectReference>,
    cause: CauseRef,
    rules: RuleProvenance,
    visibility: VisibilityScope,
    payload: E,
}

struct CommittedBatch<E, R> {
    command_id: ClientCommandId,
    actor: ActorId,
    base_revision: StateRevision,
    revision: StateRevision,
    first_event: EventSeq,
    events: Vec<EventEnvelope<E>>,
    result: R,
    event_chain_hash: ContentHash,
    state_hash: ContentHash,
}
```

A committed event contains every semantic input the reducer needs. It may use
typed definition IDs from the pinned cardpack. It MUST NOT depend on display
text, current wall time, ambient map order, a live rules query, or an unrecorded
random draw.

The reducer performs structural validation and applies the payload. It does not
rerun legality, replacement selection, target selection, or card programs.

Events include before facts when triggers, last-known information, auditing, or
inverse journal construction need them. They include after facts when the
reducer cannot derive the result from typed event inputs without consulting
rules logic.

## 8. Simultaneous and nested actions

A typed group event represents a rule action that changes several facts at the
same time.

```rust
struct AtomicGroup<T> {
    group_kind: AtomicGroupKind,
    preconditions: Vec<FactAssertion>,
    changes: Vec<T>,
    observations: Vec<ObservationRecord>,
}
```

The reducer validates all preconditions against one pre-state, journals every
change, applies the group, and exposes one post-state. Trigger collection reads
the group's observation records and may inspect its pre-state snapshots. It
does not observe a partial child order.

The group stores child changes in the order required for canonical encoding.
Rules code cannot use that encoding order to turn a simultaneous action into a
sequence.

Nested non-simultaneous actions receive separate event sequences. `parent` and
`cause` preserve the event tree while the durable stream stays linear.

## 9. Trigger and boundary work

After each reducer event, the engine collects triggered abilities against the
event's declared observation point. It stores occurrences in the pending queue
without placing them on the stack during a resolving action.

At the next rules boundary, the engine:

1. runs the central state-based-action evaluator;
2. commits one simultaneous event for all applicable actions;
3. collects resulting triggers;
4. repeats until the state-based-action set is empty;
5. orders pending triggers under APNAP and player choices;
6. creates the corresponding stack objects; and
7. advances priority or the turn machine.

These events remain part of the initiating command batch. A choice during
boundary work suspends that command transaction.

The engine may yield between bounded work slices. A yield does not create a
player-visible revision or choose a game result.

## 10. Decisions and information barriers

A `Decision` identifies one subject player, current authority, typed choice
schema, visibility scope, expected revision, and continuation. A player may
have one active decision for the current command unless the ruleset declares a
simultaneous secret-choice protocol.

The actor sends the deciding viewer a projected decision. Other viewers receive
at most a status indicating that the game awaits a player, subject to spectator
and hidden-choice policy.

An information barrier records the first point where a transaction exposes a
new hidden fact or random result outside the actor. Before that barrier, a legal
rejection may roll back the transaction. After it, an unexpected failure
becomes an engine fault unless a pinned rule defines a safe rollback procedure.

The engine prevents an illegal proposal before crossing the barrier whenever
the rules provide enough information to validate it.

## 11. Commit and durability

The match actor reaches commit only after rules execution, boundary work, and
terminal checks finish or the rules define a command boundary.

The durable store writes these values in one database transaction:

- command ID, actor, payload hash, and final command result;
- the ordered private committed-event batch;
- resulting revision, next event sequence, and event-chain hash; and
- canonical state hash plus a snapshot when policy requests one.

The match actor publishes viewer deltas after durable acknowledgment. A process
failure before acknowledgment may retry the database transaction by command
ID. A process failure after acknowledgment reloads the committed batch or a
snapshot and does not execute the command again.

In-flight decision checkpoints use a separate fenced record. Committing or
aborting the parent command deletes that record in the same durable operation.

## 12. Replay modes

Production replay loads a validated snapshot and sends each committed event to
the canonical reducer. It checks event-chain and state hashes at each committed
batch boundary. It does not run command legality, replacement selection, or
effect programs.

Audit replay loads the pinned ruleset and re-executes commands, decisions, and
recorded RNG operations. It compares the resulting private event envelopes,
batch result, revision, event-chain hash, and state hash with the durable data.

Projected replay reads committed private events through the historical viewer
projection policy. Public replay exports contain projected events or a redacted
event form; they never embed the private durable stream.

## 13. Failure classes

| Class | Example | State result | Durable result |
|---|---|---|---|
| Protocol rejection | Malformed tag | Unchanged | Optional security record |
| Command rejection | Stale revision | Unchanged | Idempotency result |
| Rules rejection | Illegal target | Rolled back | Idempotency result |
| Decision rejection | Wrong authority | Transaction remains suspended | Rejection result |
| Content rejection | Missing capability | Match cannot start | Admission result |
| Resource yield | Work slice spent | In-flight checkpoint | Fenced checkpoint |
| Resource quarantine | Declared hard bound exceeded | Faulted | Trace and private checkpoint |
| Engine fault | Overflow or invariant failure | Faulted | Trace and private checkpoint |
| Corrupt persistence | Invalid snapshot or event | Not loaded | Quarantine record |

No failure handler may skip a required effect, choose for a player, consume
unrecorded RNG, or invent a win, loss, or draw.

## 14. Golden transition cases

The executable scenario suite must cover these cases before M1 exits:

1. a valid command emits one event, commits one revision, and replays to the
   same state hash;
2. an illegal command leaves state, allocation, RNG, and event sequence
   unchanged;
3. a command emits several staged events, suspends for a decision, survives a
   checkpoint round trip, and commits one batch after the answer;
4. a replacement choice rewrites a proposal once and replay applies only the
   committed result;
5. an atomic group exposes one pre-state and post-state to trigger collection;
6. a random hidden draw gives the owner a definition and gives the opponent a
   hand-count delta with a fresh viewer handle policy;
7. a repeated command ID returns the prior result without emitting events; and
8. audit replay reproduces event envelopes and production replay reproduces
   state from those envelopes.

The checked-in Magic `.textproto` fixtures collectively implement cases 1, 2,
3, 6, 7, and 8 through production commands, checkpoints, replay, protocol
framing, and both player projections. Replacement and simultaneous-event cases
grow with their corresponding rule families.

## 15. Complete trace example

The initial hidden-draw scenario follows this trace:

```text
base revision 4
P1 library: [component 7/object 21, component 8/object 22]
P1 hand: []

command: P1 draws one
proposal: move object 22 from P1 library to P1 hand
committed event: component 8 leaves object 22 and enters new object 23
reducer: remove 22, allocate 23, update both region orders, advance event cursor
boundary work: no state-based action, trigger, decision, or terminal result
commit: revision 5, event sequence 12, new event-chain hash and state hash

P1 projection: hand gains handle H9 with the card definition
P2 projection: P1 hand count changes from 0 to 1
production replay: event 12 creates the same object 23 and state hash
audit replay: Draw command produces the same private event 12
```

The test fixture uses a definition ID or Oracle ID during setup. Runtime
matching uses the compiled dense definition ID and never the display name.
