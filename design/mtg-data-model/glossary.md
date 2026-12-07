# Glossary Audit

Status: historical

## Scope

The August 7, 2026 glossary contains 739 term headings from A through Z, with no
Q heading. This audit grouped each heading by its initial letter and checked the
state-bearing terms against the chapter reports, current Rust model, Protobuf
schema, and [Game State](../game-state.md).

The glossary defines precise names and points back to the numbered rules. A
keyword name or obsolete synonym does not need its own runtime field. The model
does need typed identities for open vocabularies and distinct types for terms
that the rules keep separate.

## A-Z coverage

| Initial | Entries | Data-model cross-check |
|---|---:|---|
| A | 54 | Ability objects, active player or team, APNAP ordering, ante, attachments, attackers, alternative costs, and adventurer faces map to typed ability, turn, zone, relation, combat, cost, and face records. |
| B | 31 | Base power and toughness, battles, battlefield existence, blockers, basic supertypes, and blood tokens require characteristics, defense and protector state, combat relations, and token definitions. |
| C | 68 | Cards, characteristics, casting, color, command objects, Commander, continuous effects, control, copying, costs, counters, and creature types require separate definition, component, object, effect, and semantic-vocabulary domains. |
| D | 46 | Damage, day and night, decks, defense, delayed triggers, dependency, designations, doors, double-faced cards, draws, and dungeons require event pipelines plus game, face, effect, and progress records. |
| E | 49 | Effects, emblems, energy, ending parts, entering, exchanges, exile, and extra turns require effect and command-zone objects, typed resource or counter state, semantic events, regions, and scheduled turn grants. |
| F | 37 | Face-up or face-down state, first strike, flipping, foretell, fortifications, and fused spells require face profiles, combat-step history, public-zone links, attachment relations, and multi-part spell choices. |
| G | 11 | Generic mana, goad, graveyard order, and game variants require typed mana costs, attack requirements, ordered regions, and pinned format records. |
| H | 18 | Hand facts, hand modifiers, hidden agendas, hidden zones, and hybrid mana require player characteristics, knowledge grants, face-down records, and branching cost symbols. |
| I | 29 | Illegal actions, illegal targets, imprint, infect, initiative, instants, intervening conditions, and the word “instead” require transactional rollback, target occurrences, tracking links, damage results, designations, timing queries, trigger predicates, and replacement effects. |
| J | 3 | Job select, jump-start, and Junk tokens fit registered mechanic programs, cast permissions, additional costs, and token definitions. |
| K | 5 | Keyword abilities, keyword actions, keyword counters, kindred, and kicker require separate definition IDs, parameter schemas, counter kinds, card types, and locked cost choices. |
| L | 34 | Lands, layers, last known information, life, linked abilities, loyalty, and loops require zone and action permissions, effect ordering, snapshots of retired objects, distinct life operations, link identities, counters, and loop resolution state. |
| M | 52 | Mana, mana abilities, mana value, meld, merged permanents, modes, monarch, multi-face cards, and multiplayer games require semantic mana lots, component arrangements, stack choices, designations, and player topology. |
| N | 7 | Names, night, nonbasic lands, nontraditional cards, and object identity require canonical name IDs, day/night state, derived supertype queries, card-class metadata, and generational objects. |
| O | 14 | Objects, ongoing schemes, opening hands, opponents, Oracle, outside-game cards, and owners require runtime roles, command-zone state, pregame state, topology queries, immutable definitions, component pools, and persistent ownership. |
| P | 63 | Players, permanents, phasing, planar resources, poison, power, preparation cards, prevention, priority, protectors, and prototypes require participant, role, status, variant, counter, characteristic, face, effect, turn, battle, and cast-alternative records. |
| Q | 0 | The glossary contains no Q heading. |
| R | 37 | Rad counters, range of influence, replacement effects, restrictions, restarts, reveals, Ring state, roles, and room state require typed counters, topology filters, proposal rewriting, game replacement, knowledge events, designations, and progress records. |
| S | 85 | Schemes, searches, shared resources, shuffles, skipped parts, sources, special actions, spells, stack objects, state-based actions, static abilities, status, stickers, subgames, subtypes, and supertypes require most base identity, region, effect, turn, knowledge, and extension seams. |
| T | 50 | Targets, teams, text changes, timestamps, tokens, toughness, triggers, turns, types, and type lines require target occurrences, team topology, layer contributions, semantic clocks, token definitions, trigger observations, and typed characteristic sets. |
| U | 18 | Unattaching, unlocking, untapping, and upkeep use relation events, progress state, permanent status, and step occurrences. Keyword headings in this group use registered mechanic programs. |
| V | 11 | Vanguard, variants, Vehicles, venture actions, and voting require command-zone objects, pinned overlays, crew and characteristic queries, dungeon progress, and simultaneous-choice coordination. |
| W | 12 | Walker tokens, walls, ward, warp, waterbend, world, worthy, and winning require definitions, cast and payment alternatives, supertype timestamps, derived predicates, and typed outcomes. |
| X | 1 | X requires a bound numeric expression whose value and choice location survive casting, copying, resolution, and replay. |
| Y | 2 | Y shares the variable-expression domain with X. “You” resolves through source or effect context and controlled-player authority. |
| Z | 2 | Zones and zone-change triggers require region identity, old and new object identities, last known information, simultaneous transition batches, and retained tracking links. |

## Terms that require distinct types

Several glossary words expose dangerous domain collisions in the current
slice:

- `Card`, physical component, printing, `Object`, permanent card, permanent
  spell, spell copy, token, ability object, and emblem identify different
  things.
- Owner, controller, source, affected object, active player, priority holder,
  decision subject, decision authority, opponent, teammate, and “you” require
  typed context. The engine cannot infer them from one player field.
- Card type, supertype, subtype, ability type, spell type, token kind, counter
  kind, status, designation, and role belong to separate vocabularies.
- Countering a spell, a counter on an object, and counting a value need separate
  operations and value types. The same rule applies to cast versus play, damage
  versus life loss, and destroy versus sacrifice.
- Enter, leave, die, discard, draw, mill, exile, return, phase, and cease to
  exist need semantic events. Snapshot differences cannot recover their causes,
  simultaneity, replacement history, or trigger observations.

## Vocabulary model

The frozen ruleset should own open vocabularies and map stable external tags to
dense IDs when it loads a cardpack.

```rust
struct MagicVocabulary {
    card_types: Registry<CardTypeId, CardTypeDef>,
    supertypes: Registry<SupertypeId, SupertypeDef>,
    subtypes: Registry<SubtypeId, SubtypeDef>,
    keyword_abilities: Registry<KeywordAbilityId, KeywordAbilityDef>,
    keyword_actions: Registry<KeywordActionId, KeywordActionDef>,
    counter_kinds: Registry<CounterKindId, CounterKindDef>,
    designations: Registry<DesignationKindId, DesignationDef>,
    rules_tags: Registry<RulesTag, RuleDefinition>,
}

struct SubtypeDef {
    id: SubtypeId,
    families: SubtypeFamilySet,
    canonical_name: StringId,
}
```

One subtype may belong to each applicable type family, such as creature and
kindred. `TypeLine` stores ordered typed sets for supertypes, card types, and
subtypes. The definition sidecar maps IDs to Oracle display text; rules code
compares IDs and family membership.

Finite engine grammar stays in enums. This includes zones, object roles,
permanent status axes, phases, steps, effect layers, event families, and
decision shapes. Extension registries cover vocabularies that rules or formats
can add without changing core control flow.

## Base model now

- Preserve the definition, component, object, role, owner, controller, source,
  and viewer identity domains named above.
- Store complete typed characteristics, semantic vocabularies, statuses,
  counters, designations, relations, progress records, and effect instances.
- Record semantic events and last known information for actions and changes
  that trigger rules.
- Carry source context and decision authority through queries, effects,
  continuations, events, and projections.
- Serialize stable vocabulary tags and pin their registry hashes in snapshots
  and replays. Player views resolve display names from the advertised cardpack.

The engine can defer individual keyword programs, obsolete aliases, and casual
variant actions. Capability checks must reject unsupported behavior before a
match starts. New keyword support should register syntax and semantics without
adding a card-specific root-state field.

## Cross-check result

The glossary adds no new root object category beyond the chapter proposals. It
does require stricter names for existing categories and confirms that generic
extension records cannot replace the core distinctions among objects,
characteristics, roles, statuses, relationships, effects, events, and rules
context.
