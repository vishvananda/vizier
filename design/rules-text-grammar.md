# Shared rules-text grammar and selection

Status: active

The [Oracle lowering reset](oracle-lowering-reset.md#3-retire-the-matcher-pipeline)
removed the whole-ability matcher path. Magic parses with Oracle Grammar and
lowers the Oracle AST by node. This page records the former design and the
shared text machinery still used by structured inputs. Retire those
dependencies before removing `vizier-content-text`.

Owner decisions, 2026-10-14:

- The base text crate (`vizier-content-text`) holds grammar machinery, clause
  shapes, the selection algebra, registries and diagnostics. It holds no
  phrases. Every dialect owns the words that spell a shape, such as Magic
  Oracle; another game's dialect is that game's table even where it copies
  Magic wording.
- Generic selection predicates are base, extensible with game leaves in the way
  [`EffectPrimitive`](shared-backend-transition.md#effectspec-the-basics-first-then-a-porting-pass)
  takes game leaves.
- The framework is written and landed at a batch boundary, not built by a
  foundation packet. Foundations then add rows, shapes and leaves to it.

This page is the design and the record of its first landing. The placement
rubric's text item in the [shared backend transition](shared-backend-transition.md#placement-rubric)
and the selection note in [existing effect porting](shared-effect-porting.md)
follow it.

## Why

The Magic compiler recognizes clauses with an ordered list of about 190
whole-clause forms and a 95-step trigger chain, many of them exact text. A
selector is spelled into each form: the static power/toughness forms list
"Creatures your opponents control get", "`<subtype>` creatures you control get",
"Untapped creatures you control get" and so on, each with its own syntax
identity, although `StaticPermanentSelector` already represents every one of
them. Triggers do not reuse the spell effect forms, and the spell cost form
accepts only the exact prefix "Spells you cast cost {".

A component analysis of the October 14 pool (24,722 pending cards, 30,622
blockers no registered family claims) split each blocker into trigger,
selector, effect and modifier parts and compared each part with the text of
the 6,336 compiled cards. 5,217 blockers consist only of parts that compile on
some card; the combination is what fails. Grouping blockers by the missing
part raises the cards whose every gap falls in a group of eight or more from
1,964 (exact clause text, today's discovery key) to 5,993. The numbers come
from regular-expression parsing and are relative sizes; the code reading above
confirms the cause.

The base crate had started the right separation in `oracle.rs` ("These
recognize source text only; the selected game admits nouns and effects") but
did it by putting Magic's English in base: "When ", " enters the battlefield, ",
"Return target ", " to its owner's hand." Any game reusing those helpers
inherited Magic wording as a base contract.

## Reference parsers

Four existing Magic parsers were reviewed for patterns (not code):

- `~/argentum-engine` (Assay, MIT): two-way phrase rules, a layered filter
  grammar where each layer handles one field, one effect-step parser reused
  after every trigger, activation and loyalty prefix, and declines grouped by
  failing token, sentence shape and missing tail, with a prefix-swap probe that
  separates "trigger missing" from "effect missing". Closest in design.
- `~/phase` (MIT/Apache except one AGPL crate): Rust and nom; a shared target
  filter parser, a clause shell that peels optional, duration and condition
  wrappers before parsing the core verb phrase, a scanning cost-modification
  parser, gaps reported as handler plus source text and clustered. Closest in
  implementation; 88.9% coverage.
- `~/ironsmith` (no license; ideas only): splits statics on anchor words and
  hands each side to a sub-parser; a recursive suffix-stripping filter parser;
  diagnostics with rule path and furthest committed span.
- `~/mtgish` (MIT): an enumerated template grammar, not a model, but 33.5k
  cards of Oracle text paired with a typed IR and thousands of selector
  phrase/filter pairs, usable as test data.

## Base and dialect

Base defines shapes and parses them by consulting the dialect it is given.
A dialect is a game-owned table or trait implementation; base functions take
it as an argument and contain no word literals outside tests.

- **Rows.** A row pairs a phrase with a typed value
  (`vizier_content_text::grammar::Row<T>`), as `define_vocabulary!` pairs a word
  with an enum value. Phrase matching is exact; case, aliases and whitespace
  are the dialect's choice.
- **Shapes.** A shape is a typed structure with slots: a zone-transition
  trigger (subject, optional origin region, optional destination region), a
  destination with an owner or controller relation, a counted draw, a life
  change, a damage clause. The dialect supplies the rows that spell its parts;
  base returns the slot spans and typed values.
- **Envelopes.** A trigger condition followed by any effect, an activation
  cost before its colon, and the optional, duration and condition wrappers are
  envelopes: base peels them with the dialect's rows and hands the remaining
  span to the game's effect forms, so spells, triggers and activations share
  one effect registry.

## Selection

`vizier_content_text::selection` defines the predicate algebra over a
`SelectionVocabulary` that each game implements:

```rust
pub trait SelectionVocabulary {
    type Characteristic; // Magic: card type, subtype, supertype, color
    type Region;         // where a selected card is: the game's zone or region leaf
    type Extension;      // a predicate only one game has
}

pub enum Selection<V: SelectionVocabulary> {
    All(Vec<Self>),
    Any(Vec<Self>),
    Not(Box<Self>),
    Has(V::Characteristic),
    ControlledBy(PlayerRelation),
    OwnedBy(PlayerRelation),
    In(V::Region),
    Source,
    OtherThanSource,
    Extension(V::Extension),
}
```

`PlayerRelation` (the source's controller, an opponent of the source's
controller) is base: every game with players has it. Combat roles, tapped
state, counters and face-down status are Magic `Extension` leaves.

The selector grammar is layered, one field per layer, and reads a
`SelectorDialect`:

1. Trailing phrases after the head, longest match first ("you control", "an
   opponent controls", "in your graveyard"), each a predicate.
2. Alternative heads joined by the dialect's coordinator ("artifact or
   enchantment"), each parsed by the remaining layers and combined with `Any`.
3. The head noun in the grammatical number the clause shape requires
   ("creatures" in a static subject, "creature" after "target").
4. Qualifiers before the head, longest multi-word match first: colors,
   supertypes, subtypes, card types used as adjectives, "other", "untapped".

The parse returns a normalized `Selection` or a gap whose component is
`Selector` and whose span is the first word no layer accepted.

A game lowers a `Selection` to its own representation and refuses what it
cannot represent exactly. Magic lowers to `StaticPermanentSelector` and to its
`TargetSpecPredicate` variants without changing their encodings, so committed
hashes and wire bytes do not move. An unrepresentable selection is a refusal
with the selector span, never a narrower selection.

The effect leaves the [porting pass](shared-effect-porting.md) is building
(regions, captured objects, owners) and selection's regions and relations are
the same references. When an effect primitive first takes a selection,
`EffectVocabulary` gains a `SelectionVocabulary` bound rather than a second
region type.

## Diagnostics

`vizier_content_text::gap::TextGap { component, start, end }` names the
component that failed (`Envelope`, `Trigger`, `Selector`, `Effect`,
`Condition`, `Duration`, `Cost`) and its byte span in the clause. Forms built on
the framework report gaps instead of rejecting the whole clause silently;
Magic's coverage carries the component into the blocker it emits. The
capability planner's discovery then keys families on the missing component
and its normalized span instead of the exact clause text, so a family is "the
cost-modification shape with a selector slot" rather than one of 435 wordings.

## The rule's predictor

`scripts/check-dependencies.py` already refuses Magic type names in kernel
crates. It also refuses a word literal used as a parsing operand in
`vizier-content-text` outside tests: an argument to `take`, `strip_prefix`,
`strip_suffix`, `split_once`, `starts_with`, `ends_with` or `find`, a match-arm
pattern, or an equality comparison. A phrase landing in base fails in the
editor's own turn through the kernel gate stage, not at integration.

## First landing

Built on the combined tree at `1ead0da035` and landed with it from
`codex/landing-unified-20261014`:

1. Base: `grammar` (rows and longest-match helpers), `selection` (algebra,
   `SelectorDialect`, layered parser) and `gap` (components and spans).
2. Base `oracle.rs`, `oracle_state.rs`, `oracle_sequence.rs` and
   `library_search.rs` keep their shapes and lose their phrases: each takes the
   dialect rows it matches, and each game declares its own.
3. Magic's first consumer is the static power/toughness subject: a general
   form `<selection> get +N/+N.` registered after the existing forms, so
   cards that compile today keep their syntax identities and programs, and
   only clauses that were refused can newly compile.
4. The predictor above.

Implemented on that branch: the base `gap`, `grammar`, `selection`, `shape`
and `sequence` modules; `oracle.rs`, `oracle_state.rs`, `oracle_sequence.rs`
and `library_search.rs` removed from base, their word-free parts kept
(`cost::cost_symbols`, `number::signed_decimal`, `sequence::sentences` with a
game-supplied protected-name length); Magic's `oracle_dialect` module
declaring its own rows with the same helper names, so call sites only changed
path; Magic's `magic_selection` vocabulary, dialect and exact lowering, and the general form
`mtg.static_fallback.selected_power_toughness.parse_clause`, registered last;
and the predictor, which reports 41 phrases in the base crate before the move
and none after it.

The base crate still holds `cardinal::ENGLISH_CARDINALS`, the English number
words a dialect reads counts with. They are a language table, not a game's
phrases; they move to the dialects if a non-English dialect needs its own.

Cost modification is not the first Magic consumer: `StaticSpellCostIncrease`
carries only a color, so "Creature spells you cast cost {1} less" needs a spell
filter in the IR, the codec and the engine, which is a declared format step.
It follows once selection lowering exists.

Later work, each in normal packets once this lands: discovery keyed on gap
components; Magic selector rows extended and the existing selector-specific
forms retired family by family; trigger envelopes routed to the shared effect
registry; the cost-modification format step.
