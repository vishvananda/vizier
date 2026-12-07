# MTG Data Model Audit

Status: historical

## Goal

Define a base Magic data model that can represent the complete ruleset while
the engine implements behavior in vertical slices. The model must preserve
typed identity, deterministic replay, hidden information, and extension points
for later mechanics.

This audit compares the Comprehensive Rules effective August 7, 2026 with the
current Rust domain model, engine transitions, Protobuf state, and player
projections. It proposes structures and invariants. It does not implement them.

## Sources and baseline

- Rules provenance: [snapshot manifest](../../research/snapshot-manifest.json)
- Local rules text after sync:
  `research/snapshots/magic-comprehensive-rules-2026-08-07.txt`
- Existing design: [Game State](../game-state.md) and
  [Architecture](../spec.md)
- Rust: `crates/vizier-magic`, `crates/vizier-content-magic`, and `crates/vizier-core`
- Audit baseline: the former MTG v1 Protobuf schema and codec, removed after
  the v2 migration

## Audit contract

Each chapter report must:

1. account for every numbered section in its chapter;
2. name current support and missing semantics;
3. propose typed data structures, identity domains, relations, and invariants;
4. identify required engine transitions, queries, events, and decisions;
5. identify snapshot, replay, projection, and protocol effects;
6. separate base-model requirements from behavior that can wait for a later
   vertical slice; and
7. list dependencies or conflicts with other chapters.

The reports should model reusable rules concepts. They must not propose one
Rust type or handler per card.

## Chapter tracker

| Rules | Chapter | Report | Status |
|---|---|---|---|
| 100-123 | 1. Game Concepts | [chapter 1](chapter-1-game-concepts.md) | Complete |
| 200-213 | 2. Parts of a Card | [chapter 2](chapter-2-parts-of-a-card.md) | Complete |
| 300-315 | 3. Card Types | [chapter 3](chapter-3-card-types.md) | Complete |
| 400-408 | 4. Zones | [chapter 4](chapter-4-zones.md) | Complete |
| 500-514 | 5. Turn Structure | [chapter 5](chapter-5-turn-structure.md) | Complete |
| 600-616 | 6. Spells, Abilities, and Effects | [chapter 6](chapter-6-spells-abilities-effects.md) | Complete |
| 700-733 | 7. Additional Rules | [chapter 7](chapter-7-additional-rules.md) | Complete |
| 800-811 | 8. Multiplayer Rules | [chapter 8](chapter-8-multiplayer.md) | Complete |
| 900-905 | 9. Casual Variants | [chapter 9](chapter-9-casual-variants.md) | Complete |
| A-Z | Glossary cross-check | [glossary](glossary.md) | Complete |

The audit covers rules chapters 1 through 9 and the glossary. The introduction
and credits contain no game-state requirements.

## Reconciliation

[Audit Reconciliation](reconciliation.md) resolves the cross-chapter conflicts
and defines the base-model boundary for implementation planning.

## Completion

The audit is complete. The next plan will stage domain, engine, compiler,
serialization, replay, and protocol changes without requiring the engine to
execute every represented mechanic in the first slice.
