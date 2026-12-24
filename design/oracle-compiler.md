# Oracle-to-Behavior Compiler

Status: normative

## Purpose

Every official or custom card enters Vizier through one content compiler. The
compiler treats structured card facts and rules prose as different inputs,
lowers complete semantics to verified effect IR or registered mechanics, and
reports every unsupported clause. Runtime code never pattern-matches Oracle
text.

`MUST`, `MUST NOT`, `SHOULD`, and `MAY` are normative.

## 1. One admission path

The production compiler accepts a versioned `CardSource` record. The Scryfall
adapter, custom-card authoring format, and test fixtures all construct this
record and retain source provenance. No official card is hand-created in a
match-state fixture or selected by a card-name branch in Rust.

The stages are explicit:

```text
raw source -> validated source -> normalized card/faces
           -> structured characteristics + Oracle clauses
           -> semantic AST -> linked AST -> verified IR/native calls
           -> cardpack record + coverage record
```

Failure at any stage produces a typed diagnostic and an incomplete coverage
status. Deck admission never treats a partially compiled card as executable.

## 2. Structured facts

The Scryfall adapter reads Oracle ID, layout, names and faces, mana cost, color
indicator, type line, numeric characteristic expressions, keywords, produced
mana, component relations, Oracle text, and game availability. Face-local
fields override absent top-level fields according to the documented layout.

Mana cost, type line, colors, power/toughness, loyalty, defense, hand/life
modifiers, keywords, produced mana, and face topology come from those structured
fields. The compiler MUST NOT rediscover them from reminder or Oracle prose.

Unknown layouts, missing required face fields, duplicate Oracle IDs, malformed
UUIDs, impossible face topology, unknown mana symbols, and upstream schema
drift fail normalization. An audit sidecar retains unconsumed upstream keys.

## 3. Oracle Grammar

The pinned Oracle Grammar parser and `oracle_ir` own Magic rules-text
syntax and canonical source AST. Compilation accepts one complete semantic
reading. A matching exported AST can be reused after verification of its
schema, provenance, source bytes and structured context. Keep the original
source text and positions for diagnostics, review and display.

## 4. Typed lowering

Each Oracle AST enum has exactly one lowering owner. Operand, instruction
and frame lowerings compose over one typed binding environment and emit
effect IR and linked definitions directly. No lowering matches a whole
ability, and none passes through an intermediate effect vocabulary. The
[lowering reset](oracle-lowering-reset.md#target-pipeline) defines the
owners, bindings, frames and structured operands.

Magic has one authoring AST. A source that is not Oracle text builds the
Oracle AST, or builds `ProgramIr` directly for a narrow engine test. It
does not use a second authoring AST. See
[sources other than Oracle text](oracle-lowering-reset.md#sources-other-than-oracle-text).

- An owner MUST match its enum exhaustively. It MUST name every handled or
  refused variant and MUST NOT use a wildcard arm.
- An owner MUST NOT inspect its parent, a sibling instruction or another
  ability to decide what a node means. Cross-node facts arrive through
  bindings.
- A form its owner accepts is available to every consumer whose slot admits
  its typed result. A consumer MAY restrict a slot only by result type or
  by a recorded slot restriction.
- Lowering is one pass over the AST and dispatches by variant. Admission
  MUST NOT depend on the order of alternatives.
- Recognizing a multi-instruction idiom is an optimization over emitted IR.
  Its output is verified again and it MUST NOT make a card admissible.
- An effect over a set lowers to one proposal batch unless the rules
  require sequential events. Programs carry registry IDs, never vocabulary
  strings.

Use registered native operations only for rule-level actions with explicit
contracts. Track scope per form and prove behavior at the engine boundary
with [printed-card compliance](real-card-compliance.md).

## 5. Linking

The linker resolves symbolic references before IR verification. Self-reference
becomes a source capture; linked abilities share a `LinkId`; named tokens and
card/face references become definition IDs; face relations become typed
component relations; and native mechanic names become numeric registry IDs.

Names are accepted only as source syntax. A linked runtime program contains
typed dense IDs and captures, never a display-name comparison.

Recursive requests share `Unseen`, `InProgress`, `Complete`, and `Failed` work
records keyed by semantic source identity. An undeclared cycle fails with its
reference path.

## 6. Typed annotations

A small tail may require facts absent from structured fields and Oracle text. A
versioned annotation can provide only a registered typed field, such as a
physical-action classification or reviewed native mechanic binding.

Annotations name Oracle ID, face/ability source range, schema, reviewer
provenance, and justification. They appear in semantic diffs and coverage
reports. An annotation cannot delete an unknown clause, replace an entire card
with opaque code, or make an incomplete parse `Verified`.

## 7. Fail-closed states

Compilation tracks each card and clause through:

```text
Unseen -> InProgress -> Complete
                     -> Failed(reason, source range, capability)
```

A lowering refusal names the AST form, the consumer slot, the node path and
the missing capability. Compilation continues past a refused ability and
reports every refusal on the card.

Card coverage statuses are `DataOnly`, `Parsed`, `Native`, `Unsupported`, and
`Verified`. An unknown sentence, extra trailing token, unsupported layout,
absent capability, invalid IR, ambiguous reference, or missing fixture prevents
`Verified`. No clause is logged and ignored.

## 8. Coverage artifact

Each card record reports Oracle ID, dense definition ID, layout, faces, status,
source/compiler hashes, ability source ranges, semantic AST hashes, syntax and
mechanic IDs, required capabilities, native operations, fixtures, annotations,
and typed failure details, including every refusing AST node.

Aggregate tables group by Oracle ID, ability, syntax form, mechanic capability,
layout, keyword, and unsupported reason. Counts are deterministic and sum to
the input corpus. The report and cardpack share source/compiler hashes.

Coverage changes are semantic diffs: source fact changed, AST changed, IR
changed, capability became available, annotation changed, fixture promoted, or
status changed. Promotion requires review when behavior changes.

## 9. Compiler smoke pack

The [smoke inputs](../fixtures/cards/vertical-slice.jsonl) exercise basic
land mana, vanilla characteristics, damage, temporary pump, countering a
spell and a creature-entry trigger. The pack uses the production grammar,
lowering and verification path. [Artifact rebuild](../scripts/update-vertical-slice.sh).

## 10. Conformance

Every package has accepted, near-miss, trailing-clause, ambiguity, linking,
lowering, verifier, and state-transition fixtures. Corpus CI recompiles all
rows, confirms coverage totals, rejects unknown layouts and source keys, and
compares the semantic report with the reviewed baseline.

A `Verified` card needs complete parsing or reviewed native lowering, a verified
program for each ability, and fixtures for every legal path plus declared
interactions. Those fixtures are card-specific. A foundation case that uses
the card does not verify it. Its AST is reviewed against the printed Oracle
text before promotion. Cardpack loading verifies compiler, source, ruleset, IR, native
registry, and coverage hashes before deck admission.
