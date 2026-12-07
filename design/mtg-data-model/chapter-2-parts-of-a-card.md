# Chapter 2 Audit: Parts of a Card

Status: historical

## Result

The source adapter keeps a few printed fields, but the cardpack discards most of
them and reduces each definition to `Land`, `Creature`, or `Instant`. The base
model needs a complete typed characteristic record before the engine can
implement layers, copies, multi-face cards, name choices, or card-type rules.

The match should reference immutable face definitions and store the choices and
effects that alter those definitions. It should not copy printed text into each
object.

## Section coverage

| Rules | Current slice | Base model required now | Execution that can wait |
|---|---|---|---|
| 200 | `NormalizedCard` keeps faces, but `CardPack` reads the first face and drops most card parts. Runtime objects expose a definition ID and three scalar modifiers. | Represent each face and each characteristic-bearing part. Keep art, frame, credit, legal text, and printing data in a display sidecar. Let tokens and copies carry the same characteristic value type as cards. | Rendering alternate frames and printed card layouts. |
| 201 | Source records hold one string name. Runtime definitions discard it. The compiler matches self-reference by interpolating that string. | Add typed name IDs, sets of current names, interchangeable-name equivalence, and a frozen Oracle name catalog. Compile self-reference to a source binding. | Name-changing effects, name stickers, and every name-choice restriction. |
| 202 | The normalizer stores mana symbols as strings. The cardpack accepts generic digits and six one-symbol mana kinds. It derives no color or mana value. | Parse a typed mana-cost expression, distinguish no cost from `{0}`, store a color indicator, and derive base color and mana value from face, copy, stack choice, and component arrangement. | Payment behavior for hybrid, Phyrexian, snow, variable, and alternate costs. |
| 203 | The importer leaves illustration data in an untyped audit sidecar. | Keep illustration identity in a presentation record outside rules state. | Art selection and rendering. |
| 204 | The source and cardpack omit color indicators. | Store `ColorSet` on each face and include it in base and copiable color derivation. | Color-changing layer execution. |
| 205 | `TypeLine` stores card types and subtypes as strings, treats supertypes as card types, and splits multiword subtypes. `DefinitionKind` permits one of three types. | Add fixed card-type and supertype sets plus family-tagged subtype IDs. Define typed set, add, and remove operations for layer four. | Full dependency ordering for type-changing continuous effects. |
| 206 | The source sidecar may retain set data, but no semantic definition fact identifies names first printed in a set. | Store printing data in a sidecar and store an immutable `OriginSetSet` on the Oracle definition for the three rules queries that use original-print history. | Tournament-format legality and presentation of rarity or expansion symbols. |
| 207 | The compiler splits Oracle text into lines and recognizes five exact clause forms. It does not distinguish rules text from reminder, flavor, ability-word, or flavor-word text in source data. | Store compiled ability definitions as the executable owner. Keep exact Oracle text and annotated text spans in a cold source sidecar. Store deck-time printed-text choices that affect rules. | Broad Oracle grammar coverage and decorative text rendering. |
| 208 | Creature definitions accept fixed integer power and toughness. Runtime objects keep cumulative deltas that reset each turn. | Store optional numeric expressions, characteristic-defining programs, copiable entry choices, and dormant continuous modifiers. Derive base and current power and toughness through layers. | Every `*` expression and the full layer 7 evaluator. |
| 209 | The source adapter reads loyalty as text, then the cardpack drops it. | Store an optional loyalty expression and use a typed loyalty counter kind on permanents. Mark loyalty costs in ability definitions. | Planeswalker entry replacement, loyalty activation limits, damage, and state-based actions. |
| 210 | The source adapter reads defense as text, then the cardpack drops it. | Store an optional defense expression and use a typed defense counter kind on permanents. | Battle entry replacement, damage, protector choice, and state-based actions. |
| 211 | No model field represents a vanguard hand modifier. | Store a checked signed hand modifier on the relevant face definition. | Applying it during Vanguard setup and maximum-hand-size queries. |
| 212 | No model field represents a vanguard life modifier. | Store a checked signed life modifier on the relevant face definition. | Applying it during Vanguard setup. |
| 213 | The audit sidecar can retain unknown input keys, but the cardpack has no printing sidecar contract. | Define printing and display records keyed by definition and face. Exclude collector number, rarity, language, credit, and legal text from match state and its hash. Keep the interchangeable-name indicator as imported evidence for rule 201.3. | Client display and localized printing selection. |

## Definition model

The cardpack should own the following semantic shape. IDs may use dense indexes
after the loader validates the frozen pack.

```rust
struct CardDefinition {
    id: CardDefId,
    oracle_key: OracleKey,
    layout: CardLayout,
    faces: ArenaRange<FaceDefId>,
    default_face: FaceDefId,
    component_rule: ComponentRule,
    related: DefinitionLinks,
    origin_sets: OriginSetSet,
    color_identity: ColorSet,
}

struct FaceDefinition {
    id: FaceDefId,
    card: CardDefId,
    printed: PrintedCharacteristics,
    abilities: ArenaRange<AbilityDefId>,
    display: FaceDisplayId,
}

struct PrintedCharacteristics {
    names: NameSet,
    mana_cost: Option<ManaCostExprId>,
    color_indicator: ColorSet,
    type_line: TypeLine,
    power: Option<NumberExprId>,
    toughness: Option<NumberExprId>,
    loyalty: Option<NumberExprId>,
    defense: Option<NumberExprId>,
    hand_modifier: Option<GameInt>,
    life_modifier: Option<GameInt>,
}

struct TypeLine {
    supertypes: SupertypeSet,
    card_types: CardTypeSet,
    subtypes: OrderedSmallSet<SubtypeId>,
}

enum Supertype { Basic, Legendary, Ongoing, Snow, World }

struct SubtypeId {
    family: SubtypeFamily,
    tag: RulesTag,
}

enum SubtypeFamily {
    Artifact,
    Battle,
    Creature,
    Dungeon,
    Enchantment,
    Land,
    Plane,
    Planeswalker,
    Spell,
}
```

`Option<ManaCostExprId>` distinguishes an absent mana cost from a present zero
cost. `NumberExprId` supports constants, `*`, arithmetic, and a verified
characteristic-defining program. A missing numeric characteristic stays
missing; a rule query may supply zero in the cases that rule 208 names.

The ruleset owns the vocabulary behind each `RulesTag`. The cardpack stores a
subtype's family with its tag, so the compiler and layer evaluator can reject a
Forest subtype on an object with no land type. The parser must use the pinned
subtype catalog to preserve names such as `Time Lord` and planar types such as
`Bolas's Meditation Realm`.

## Names and source binding

Name identity needs a catalog that covers the pinned Oracle reference, not the
cards in one match. Rule 201.4 permits a player to choose names outside the
format.

```rust
struct OracleNameCatalog {
    hash: ContentHash,
    names: Arena<CardNameId, NameEntry>,
    equivalence: DenseMap<CardNameId, NameEquivalenceId>,
    choice_facts: DenseMap<CardNameId, NameChoiceFacts>,
}

struct NameSet {
    values: OrderedSmallSet<CardNameId>,
}

enum ObjectTerm {
    AbilitySource,
    GrantingAbilitySource,
    LinkedSource(LinkSlotId),
    ChosenName(ValueSlotId),
}
```

The compiler resolves a printed self-reference, shortened name, and alternate
title to `AbilitySource`. It resolves rule 201.5a's grant relationship to a
typed source link that can follow the source's new object in a public zone.
Copying or granting an ability preserves those bindings. It does not rewrite
Oracle strings during a match.

A name-choice decision sends a projected catalog key or search result and
records `CardNameId` in the committed answer. Replay pins the catalog hash.
Chosen-name queries expand that ID through `NameEquivalenceId`. Name comparison
uses three typed predicates because rules 201.2a, 201.2b, and 201.2c treat empty
name sets in different ways: `SharesName`, `GroupHasDifferentNames`, and
`IsDifferentNameFrom`. None invents a placeholder name.

## Characteristic derivation

The engine needs three views already named in `design/game-state.md`:

```rust
struct CharacteristicViews {
    base: BaseCharacteristics,
    copiable: CopiableValues,
    current: CurrentCharacteristics,
}

struct CurrentCharacteristics {
    names: NameSet,
    mana_cost: Option<ManaCostExprId>,
    colors: ColorSet,
    type_line: TypeLine,
    power: Option<GameInt>,
    toughness: Option<GameInt>,
    loyalty: Option<GameInt>,
    defense: Option<GameInt>,
    abilities: OrderedSmallSet<AbilityInstanceRef>,
}

struct AbilityInstanceRef {
    definition: AbilityDefId,
    origin: AbilityOrigin,
}

enum AbilityOrigin {
    Printed,
    CopiableEffect(EffectId),
    Granted(EffectId),
    Intrinsic(RulesTag),
}
```

`FaceState`, `CopyState`, component arrangement, cast choices, and permanent
entry choices supply the inputs. Continuous effects supply typed patches. The
engine may cache the result with a dependency epoch; snapshots store the
inputs, not the cache.

Type changes need semantic operations instead of direct mutation:

```rust
enum TypePatch {
    SetCardTypes { types: CardTypeSet, retain: CardTypeSet },
    AddCardTypes(CardTypeSet),
    RemoveCardTypes(CardTypeSet),
    SetSubtypes { family: SubtypeFamily, values: SubtypeSet },
    AddSubtypes(SubtypeSet),
    RemoveSubtypes(SubtypeSet),
    AddSupertype(Supertype),
    RemoveSupertype(Supertype),
}
```

The Magic layer operation enforces rule 205.1's instant-or-sorcery retention,
artifact-creature wording, and subtype-family pruning. Cards keep counters,
stickers, damage, and effect instances when a type change makes those facts
dormant.

## Mutable printed choices

Some cards acquire a rules-relevant printed choice before the match. Cryptic
Spires supplies the chapter's example. The component must preserve that choice
through zone changes and expose it to base and copiable derivation.

```rust
struct CardComponentState {
    // identity, owner, definition, and origin omitted
    printed_choices: TypedValueSet,
}
```

The definition declares the schema and legal options. Deck submission or game
setup validates the values. Snapshots, replay setup, and private protocol
messages serialize them. Player projections reveal them under the same rules
as the card face.

## Engine and boundary requirements

The model needs the three name predicates, valid name and subtype choices, mana
value in context, current colors, type membership, base power or toughness,
and printed-versus-current characteristic queries. The compiler should emit
those queries and `TypePatch` operations rather than inspect source text.

Committed events must capture changes to face state, copy state, component
choices, and continuous-effect instances. A zone-change event must identify the
old object, the new object, component lineage, before and after regions, and
the last-known characteristic record. Replay then derives the same current
view without serializing a stale derived cache.

The Protobuf cardpack schema needs stable tags for every definition field,
expression, name relation, subtype family, and sidecar reference. The private
snapshot needs component choices and live derivation inputs. Player snapshots
need current visible names, colors, types, numeric characteristics, and ability
summaries instead of a bare `DefinitionId` whenever an effect changes them.
Hidden faces and face-down objects receive redacted characteristics and rotated
view handles.

## Invariants

1. One immutable definition owns each printed semantic fact; presentation
   records do not answer rules queries.
2. Each current characteristic comes from the pinned definition plus explicit
   live inputs and the ordered continuous-effect system.
3. An absent mana cost differs from a zero cost, and an absent numeric
   characteristic differs from a computed zero.
4. Each subtype carries one family and corresponds to a current card type.
5. Name equality uses sets and the pinned interchangeability relation.
6. Ability source references use object or lineage identity, not a name string.
7. The canonical hash includes live choices and effect inputs and excludes
   derived characteristic caches and display sidecars.

## Delivery split

### Base model now

- Add all definition, face, name, mana-cost, color, type-line, numeric, and
  modifier fields above.
- Add the full Oracle name and subtype catalogs to the frozen content identity.
- Preserve face, copy, component arrangement, entry choices, and printed choices
  in live state.
- Replace scalar power and toughness modifiers with typed continuous-effect
  inputs.
- Extend private and projected schemas for visible current characteristics.

### Deferred vertical slices

- Implement the complete layer evaluator and all numeric expressions.
- Add every name-changing, copy, type-changing, color-changing, and face-layout
  rule.
- Add Vanguard setup and the three original-printing card effects.
- Expand Oracle parsing after the compiler can represent each parsed operation.

## Cross-chapter dependencies

- Chapter 1 defines characteristics, colors, objects, ownership, counters, and
  copying boundaries.
- Chapter 3 consumes `CardTypeSet`, subtype families, loyalty, defense, and
  Vanguard modifiers.
- Chapter 4 defines zone context and the new-object boundary used by mana value,
  name links, and last-known information.
- Chapter 6 defines characteristic-defining abilities, continuous effects,
  source binding, and replacement effects.
- Chapter 7 defines multi-face layouts, copies, stickers, meld, split cards,
  Adventures, and the layer system.
- Chapter 9 defines Vanguard and the formats that use nontraditional cards.

`design/game-state.md` already sketches face definitions and characteristic
views, but it needs the name catalog, printed-choice state, typed subtype
families, absent-value rules, and projected current characteristics described
above.
