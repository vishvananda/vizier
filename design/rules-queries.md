# Typed Rule Queries

Status: normative

## Purpose

Rules code, effect programs, command validation, and projection need derived
answers without reading cached fields or scanning arbitrary extension state.
This document defines that boundary.

`MUST`, `MUST NOT`, `SHOULD`, and `MAY` are normative.

## 1. Query families

The first query registry contains these typed families:

| Family | Input | Result |
|---|---|---|
| Permission | actor, rules player, action, source | allowed or denied with contributors |
| Restriction | subject, operation, context | ordered applicable restrictions |
| Cost | payer, action, base typed cost | locked typed cost and contributors |
| Target | source, controller, target spec, candidate | legal/illegal and reason |
| Controller | object and time context | player ID |
| Characteristics | object, requested fields, time context | typed characteristic record |
| Visibility | viewer, subject, requested fact | typed visibility grant |
| Terminal | game instance and boundary | no result or typed game result |

Inputs and results are closed enums and structs. A query never accepts a field
name, Oracle text, JSON value, callback, or arbitrary predicate from a card.
New fundamental query kinds require a ruleset capability and registry version.

The API shape is:

```rust
fn evaluate(
    state: &MatchState,
    query: RuleQuery,
    context: &mut QueryContext,
) -> Result<QueryAnswer, QueryFailure>;
```

The query and answer variants must match. Domain conversion rejects an
impossible pair before it enters a cache or effect program.

## 2. Query context

`QueryContext` carries only evaluation facts:

- pinned ruleset and capability set;
- committed state revision and current private transaction epoch;
- source, cause, controller, affected player, and game instance when present;
- evaluation time (`Current`, `EventPreState`, `LastKnown`, or a locked cast
  context);
- dependency collector;
- contributor trace sink;
- recursion stack and recursion policy;
- deterministic work budget; and
- cache policy (`Normal`, `VerifyHit`, or `UncachedReference`).

It has no wall clock, socket, database handle, ambient RNG, filesystem access,
or mutable authoritative-state reference. A query cannot emit an event or open
a decision.

Last-known queries name an immutable `LastKnownId`; they do not silently fall
back to current state. Cost and target queries name the locked action or stack
object when the rules require choices to remain fixed.

## 3. Contributors and ordering

A base evaluator produces the ruleset's answer before continuous effects,
restrictions, format policy, or extension contributions. Candidate indexes then
return a superset of possible contributors. The evaluator filters and applies
them in the pinned semantic order.

Each applied or rejected contributor can record:

```text
contributor ID and source
query family and capability
predicate result
semantic ordering key
input summary and output summary
rules provenance
dependencies read
work charged
```

The trace is private. A player-facing rejection is produced by a separate
redaction policy and cannot include hidden candidate identities.

Ordering is typed. Magic characteristic queries use layer, sublayer,
dependency, timestamp, and stable effect ID. Permission and restriction
queries use their rules-defined precedence. Registration order, hash-map order,
and parallel completion order never break ties.

## 4. Dependencies and caches

Every authoritative read records a typed `FactKey`, such as:

```text
ObjectZone(ObjectId)
ObjectController(ObjectId)
ObjectCharacteristics(ObjectId, CharacteristicMask)
PlayerResources(PlayerId, ResourceKind)
RegionOrder(RegionId)
ActiveEffects(QueryFamily, CandidateIndexKey)
FormatPolicy(PolicyFact)
Knowledge(ViewerId, KnowledgeSubject)
GameBoundary(GameInstanceId)
```

A cache entry stores the query key, answer, exact dependency set, dependency
epochs, ruleset version, and trace summary. Mutations invalidate every entry
whose recorded fact changed. A whole-state epoch is allowed only as the correct
reference implementation or for a documented family whose answer can observe
the whole state.

`UncachedReference` runs the complete evaluator and records dependencies but
does not read or populate acceleration caches. `VerifyHit` returns the cached
answer only after recomputing the uncached answer and comparing the full typed
value and contributor order. CI and sampled debug matches use this mode.

## 5. Recursion

The context pushes a canonical `QueryKey` before evaluation. Encountering an
active key returns `QueryFailure::Cycle` unless that query family declares a
pinned rule-specific recursion procedure.

Magic continuous effects do not resolve a cycle by returning the cached value,
the base value, zero, or the previous frame. Their layer/dependency evaluator
builds the required dependency graph and applies the Comprehensive Rules'
ordering procedure. A graph cycle is handled only by that procedure and is
reported in the trace.

Projection and legality queries fail closed on an undeclared cycle. An
acceleration cache never doubles as a semantic recursion breaker.

## 6. Family contracts

Permission answers begin with the ruleset default and apply typed grants and
denials. The result includes a stable public error code but retains private
contributors separately.

Restriction answers are data, not booleans. They can constrain zone, timing,
quantity, source, destination, payment source, attack/block relation, or
selection. The caller applies all returned restrictions.

Cost evaluation has explicit stages: base/alternative, additional, increases,
reductions, and minimums. It returns a checked `LockedCost` plus provenance.
Payment is a command/effect operation, not a query.

Target evaluation checks one candidate against one compiled `TargetSpec` at a
declared time. Target-set legality separately checks cardinality, uniqueness,
division, and cross-target constraints.

Controller and characteristic answers use last-known information only when the
caller requests the correct time context. Derived characteristics never become
a second mutable object record.

Visibility returns a capability such as count-only, handle-only, definition,
face, characteristics, order, or full rules access. Projection code emits only
facts covered by that capability.

Terminal evaluation runs only at ruleset-declared boundaries. It returns a
typed result with winners, losers, draw facts, and provenance; resource limits
or server policy cannot manufacture a game result.

## 7. Extension registration

An extension registers a contributor with:

- one query family and typed candidate-index keys;
- source and lifetime;
- a verified typed predicate and transformation program;
- semantic ordering data;
- required read capabilities; and
- a declared maximum work charge.

It cannot subscribe to every query, inspect raw state, introduce a query kind at
runtime, or mutate state. Native contributors use the same registration record
and query trace as IR contributors.

## 8. Testing contract

Each family requires base, contributor-order, hidden-trace redaction, cycle,
cache invalidation, uncached-reference, and budget tests. Generated small states
compare `Normal`, `VerifyHit`, and `UncachedReference` answers. A cache mismatch
is an engine fault, not a recoverable player error.
