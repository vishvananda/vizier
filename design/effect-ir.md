# Effect IR Version 0

Status: normative

## Purpose

Effect IR v0 is the card-scale behavior representation shared by official
Oracle compilation and typed custom cards. It describes queries, choices, and
event proposals. It cannot mutate authoritative state.

`MUST`, `MUST NOT`, `SHOULD`, and `MAY` are normative.

## 1. Program kinds and capabilities

A program declares one kind:

- spell or ability resolution;
- activated-cost procedure;
- trigger condition or trigger resolution;
- replacement or prevention transformation;
- continuous-effect contribution;
- state-based predicate/action; or
- projection contribution.

It declares every required capability. The loader rejects a program when the
pinned ruleset lacks one, even when a test path would not execute the missing
operation.

Capabilities name reusable semantics such as target validation, damage
proposal, life change, zone move, draw replacement, counter placement, token
creation, characteristic query, or a registered native mechanic. They never
name a card.

## 2. Values and registers

Registers are immutable, numerically identified, and typed. V0 value types are:

```text
Bool, Int, Player, Object, ObjectSet, Region, Definition, Ability,
Target, TargetSet, Cost, Payment, Characteristics, Duration,
EventProposal, EventSet, DecisionOptionSet, Visibility, Unit
```

`Int` is a checked signed rules integer. Collection values carry a declared
maximum cardinality. IDs are dense typed domain IDs resolved by the content
linker. Text, UUIDs, card names, and property bags are not runtime values.

Program parameters, captures, and continuation slots have stable numeric tags
and types. Captures distinguish source-at-creation, controller-at-creation,
locked target, last-known reference, chosen value, and linked ability facts.

## 3. Structured operations

V0 uses typed registers with structured control flow. Its operation families
are:

| Family | Operations |
|---|---|
| Values | constant, copy typed capture, checked arithmetic, compare |
| Query | invoke a registered typed rule query |
| Selection | select finite candidates, filter, order, require cardinality |
| Targets | validate candidate, validate locked target set |
| Costs | calculate, lock, request payment, validate payment |
| Decisions | choose one/many, order, divide, name value |
| Events | construct proposal, attach cause, propose, replace, prevent |
| Scheduling | create trigger, delayed effect, continuous effect, expiration |
| Control | `If`, finite `ForEach`, return, fail with typed code |
| Native | call one registered mechanic operation by numeric ID and signature |

An operation may query, create an IR-local value, emit an event proposal, or
suspend. Only the host proposal pipeline and reducer can change state.

`If` branches cannot export branch-local registers in v0. `ForEach` iterates a
finite typed collection in its declared semantic order, introduces one scoped
item register, and declares a maximum cardinality plus termination authority.
General backward jumps are absent from v0.

Predicates, value expressions, references and durations are typed operand
trees stored with the program. A program MUST NOT open-code them as register
sequences that a consumer has to recognize by shape.

- Object selection takes one predicate tree: conjunction, disjunction,
  negation and typed atoms over characteristics, control, ownership, zone,
  state, relations and bound sets. Evaluation visits each candidate once,
  short-circuits and builds one result. The evaluator chooses the narrowest
  candidate source that the conjuncts permit.
- Targets, affected sets, trigger and replacement subjects, searches, counts
  and costs MUST use that predicate. A selector or query that fixes one
  predicate in its name is a defect.
- Counts, sums, maxima and distinct counts are one aggregate over a selection.
- Vocabulary operands are registry IDs resolved by the linker. A program
  MUST NOT carry a subtype, keyword, counter or card name as text, and
  evaluation MUST NOT look one up by name.
- An effect over a set MUST use one proposal batch. `ForEach` over
  single-object proposals MUST declare the rule that requires sequential
  events.

## 4. Decisions and suspension

A decision operation declares its deciding-player register, option type,
cardinality, visibility, stable continuation slot, and maximum option count.
Execution serializes:

- program and instruction identity;
- live typed parameters, captures, and registers;
- parent command and expected revision;
- deciding subject and authority;
- the typed option schema;
- remaining deterministic work budget; and
- private proposal/replacement context when applicable.

Resume rebuilds legal options from authoritative working state and validates
the answer. It does not trust the previously projected option list. Each path
after a suspending operation must either return, suspend again at a different
slot, or advance toward a verifier-proven finite boundary.

## 5. Event proposals and replacement programs

`ProposeEvent` consumes a typed proposal value containing source, cause,
controller, affected identities, rule context, and payload. The host assigns a
proposal ID and runs replacement/prevention selection before constructing a
committed event.

A replacement program receives a typed proposal and returns exactly one of:

- unchanged/not applicable;
- replaced proposal;
- prevented proposal;
- ordered child proposals; or
- a decision plus a continuation that will produce one of those results.

It cannot apply the reducer, emit an unrelated committed event, or mark another
replacement consumed. The host owns consumed-instance tracking and recomputes
candidates after every rewrite.

## 6. Native mechanic operations

A native operation registry entry contains:

```text
stable numeric operation ID
semantic version and rules provenance
typed parameter and result signature
required host capabilities
allowed query families and proposal kinds
visibility and suspension contract
deterministic base and per-item work charge
serialization support version
```

Native code implements a reusable mechanic, not an Oracle ID or card-name
branch. It reads through checked host queries and emits ordinary proposals or a
typed suspension. The registry rejects undeclared reads, proposal kinds, or
capabilities. Native operations cannot access arena internals.

## 7. Verification

The verifier checks before cardpack promotion:

1. IR version, program kind, and serialization support;
2. unique register definitions and exact operand/result types;
3. lexical initialization and scope for branches and loops;
4. operation and native signatures;
5. declared versus used capabilities;
6. collection bounds, target cardinality, and checked numeric operations;
7. finite iteration authority and stable order;
8. unique continuation slots and suspension liveness;
9. legal proposal kinds for the program kind;
10. capture availability at the ability's creation/resolution time;
11. a deterministic worst-slice work bound, including the structural bound
    of every operand tree;
12. no selection or aggregate over a game collection inside an iteration
    over a game collection, unless the outer item bounds the inner candidate
    source; and
13. a declared sequencing rule for every proposal inside an iteration.

Unknown operations, values, native IDs, capabilities, or proposal fields fail
closed. Optimization runs only after verification and the optimized program is
verified again.

## 8. Work charging

Work units measure semantic operations, not elapsed time:

| Operation | Charge |
|---|---:|
| Constant, capture, compare, checked arithmetic | 1 |
| Typed query | 2 plus query contributor work |
| Candidate selection/filter | 2 plus 1 per examined item and 1 per predicate atom evaluated |
| Aggregate | 2 plus the selection charge |
| Target or cost validation | 3 plus typed component work |
| Decision construction | 3 plus 1 per option |
| Proposal construction or emission | 2 |
| Native call | registry base plus declared per-item work |
| Branch | 1 plus selected branch |
| Finite iteration | 1 plus body charge per actual item |

The interpreter decrements a budget before each operation. A soft slice limit
serializes an internal continuation. A hard bound quarantines the transition
with its trace. Neither path skips an effect, chooses for a player, or creates a
terminal result.

## 9. Reference programs

The checked Rust fixtures compile and print three v0 programs:

1. **Targeted damage spell:** load the locked target, validate it against a
   creature-or-player target spec, build `Damage(2)`, and propose it.
2. **Enter trigger:** load the triggering permanent's captured controller,
   build `LifeChange(+1)`, and propose it when the registered zone-entry
   subscription creates the trigger.
3. **Damage prevention replacement:** read an incoming damage proposal, query
   whether its affected object is the protected source, subtract one with a
   floor at zero, and return a replaced or prevented proposal.

These programs are examples of syntax/mechanic coverage. They contain no card
definition ID or display name. The verifier tests their exact capabilities,
register types, work charges, and stable inspection form.

## 10. Evolution

V0 receives no semantic reinterpretation after a released cardpack uses it.
New optional metadata may use a new serialized tag. A changed operation meaning,
value domain, control-flow rule, or work charge requires a new IR version or an
explicit retained evaluator. Cardpacks pin the IR and native registry versions.

The [lowering reset](oracle-lowering-reset.md#reset-rules) starts a new IR
baseline. Its operation, query, selector, contribution and action tags are
assigned for the target vocabulary, and tags of removed pre-reset entries are
not reserved. No evaluator, upcaster or hash adapter is retained for a
pre-reset version. Loaders reject pre-reset cardpacks by version, and packs
are recompiled. The rules of this section apply again from the baseline the
reset closes on.
