# State interoperability source index

Status: active

Companion to [the comparative review](bot-state-interoperability.md). Paths are
relative to the pinned local repository roots recorded there. Symbols are more
stable than line numbers. This is an inspected source map, not an exhaustive
classification of all nested fields or a report of foreign test execution.

## Vizier: `/Users/vishvananda/vizier-bot-public-analysis`

- `crates/vizier-magic/src/state/topology.rs`: match, player, turn and combat state.
- `crates/vizier-magic/src/state/entity.rs`: components, object representation,
  incarnation-related references, costs and permanent state.
- `crates/vizier-magic/src/state/entity_effect.rs`: production effect families.
- `crates/vizier-magic/src/state/entity_record.rs`, `state/region.rs`,
  `state/evaluation.rs`: retained records, visibility/location and evaluation.
- `crates/vizier-magic/src/game/in_flight.rs`: `InFlightAction`, including private
  RNG and transaction fences that must not become observation payloads.
- `crates/vizier-magic/src/game/analysis/semantic_references.rs`: native reference
  graph work; see the coverage ledger for current admission restrictions.
- `crates/vizier-magic/src/game/semantic_setup.rs` and its focused tests: independent
  construction through production setup/reducer machinery.
- `design/bot-state-coverage.md`, `design/bot-effect-state.md`: detailed native
  owner audits and explicit remaining work.

## Phase: `/Users/vishvananda/phase`

- `crates/engine/src/types/game_state.rs`: `declare_game_state!`, `GameState`,
  `PersistedGameState`, `StackEntry`, `StackPaidSnapshot`, `WaitingFor`,
  `ProductKnowledgeState`, and `prepare_for_restore`.
- Same file: `raw_ingress_refuses_a_redacted_client_wire_projection` is the
  paired positive/negative persistence boundary test inspected in this review.
- `crates/engine/src/game/game_object.rs`: `GameObject`, base and current faces,
  counters, attachments, printed identity and runtime ability definitions.
- `crates/engine/src/types/identifiers.rs`: `ObjectIncarnationRef`; its comment
  explains reused storage identity versus changed rules incarnation.
- `crates/engine/src/types/player.rs`: `Player`, resources and history flags.
- `crates/engine/src/game/combat.rs`: `CombatState`, `AttackerInfo` and damage
  assignments, including declaration history distinct from current membership.
- `crates/engine/src/types/resolution.rs`: `ResolutionFrame`, continuation
  payloads and `ResolutionStack`.
- `crates/engine/src/game/visibility.rs`: `filter_state_for_viewer`, especially
  projection marking, knowledge/continuation clearing and RNG redaction.
- `crates/server-core/src/filter.rs`: `filter_state_for_player` delegates to the
  engine visibility owner; player-facing event filtering is separate.
- `crates/phase-ai/src/determinize.rs`: `determinize_opponents`, full-clone start,
  own-zone preservation, residual identity-swap fields and missing-pool behavior.
- `crates/phase-ai/src/config.rs`: `determinization_samples` defaults/presets.
- `crates/phase-ai/src/saved_state.rs`: persisted game restoration path.
- `client/src/services/gameStateExport.ts`: client-store debug export. A debug
  archive containing `gameState` does not establish authoritative persistence.

## Forge: `/Users/vishvananda/forge`

All Java paths below start at `src/main/java/` within the named module.

- `forge-game`: `forge/game/Game.java`: authoritative game state, handlers,
  history, timestamps and LKI references.
- `forge-game`: `forge/game/GameView.java`: trackable presentation with backing
  runtime references, rather than a self-contained hypothetical engine root.
- `forge-game`: `forge/game/card/Card.java`: timestamped changed-value tables,
  `rememberedObjects`, permissions and multiple identity/time concepts.
- `forge-game`: `forge/game/card/CardView.java`: `mayPlayerLook`, `canBeShownTo`,
  `canFaceDownBeShownTo` and hidden presentation IDs. Face visibility is separate.
- `forge-game`: `forge/trackable/TrackableProperty.java`: typed view properties;
  `Remembered` is a string while native remembered objects are references.
- `forge-game`: `forge/game/combat/Combat.java`: bands, ordering, LKI, damage map
  and first-strike participants.
- `forge-game`: `forge/game/StaticEffect.java`: source, ability, affected
  objects/players, timestamp and script parameters.
- `forge-game`: `forge/game/trigger/TriggerHandler.java`: delayed trigger lists.
- `forge-game`: `forge/game/spellability/SpellAbilityStackInstance.java`: nested
  stack occurrences, source ability and selected/remembered modes.
- `forge-game`: `forge/game/GameSnapshot.java`: internal mapped copy/restore.
- `forge-game`: `forge/game/GameState.java`: distinct text scenario/puzzle state,
  player/zone setup, attachments, remembered links, precast and stack setup.
- `forge-ai`: `forge/ai/simulation/GameCopier.java`: internal copy, disabled
  hidden pruning and explicit history/relationship TODOs.
- `forge-ai`: `forge/ai/simulation/GameSimulator.java`: `COPY_STACK` default and
  optional evaluation comparison; neither establishes observation equivalence.
