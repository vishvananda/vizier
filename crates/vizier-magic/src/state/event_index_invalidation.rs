use super::{GameInstanceId, MagicEventKind, MagicState};
use crate::state::CharacteristicIndexDirtyReason;

pub(super) fn invalidate_for_event(state: &mut MagicState, event: &MagicEventKind) {
    match event {
        MagicEventKind::CardsDrawn { cards, .. }
        | MagicEventKind::ZoneChanged(cards)
        | MagicEventKind::ObjectsMerged { spell: cards, .. } => {
            if state.effects().is_empty() && state.relations().is_empty() {
                return;
            }
            // A zone move can expire effects without an explicit EffectRemoved event.
            // Rebuild within the transfer's games, never in unrelated runtimes.
            // This runs before the zone move applies, so an empty game has nothing to expire.
            for game in cards.entity_games() {
                if state.instances.runtime(game).is_some_and(|runtime| {
                    runtime.effects.is_empty() && runtime.relations.is_empty()
                }) {
                    continue;
                }
                invalidate_effects(state, game, CharacteristicIndexDirtyReason::Zone);
            }
        }
        MagicEventKind::EffectCreated(effect)
        | MagicEventKind::EffectRemoved { before: effect, .. }
        | MagicEventKind::RegenerationShieldUsed { before: effect, .. }
        | MagicEventKind::EffectChanged { before: effect, .. } => {
            // Proposal and duration candidates have incremental event updates.
            state.invalidate_characteristic_effect_index_for(
                effect.game,
                CharacteristicIndexDirtyReason::Effect,
            );
        }
        MagicEventKind::RelationCreated(relation)
        | MagicEventKind::RelationRemoved {
            before: relation, ..
        } => {
            state.invalidate_characteristic_effect_index_for(
                relation.game,
                CharacteristicIndexDirtyReason::Relation,
            );
        }
        // Static-source candidates refresh from the owning object store's
        // bounded mutation log, including zone, copy and face changes.
        // Other indexes store candidate identities rather than mutable values.
        MagicEventKind::ObjectCreated { .. }
        | MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::CardSpecialized(_)
        | MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::RoomDoorsUnlocked { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. }
        | MagicEventKind::OpeningHandChanged { .. }
        | MagicEventKind::GameInstanceCreated(_)
        | MagicEventKind::GameInstanceStatusChanged { .. }
        | MagicEventKind::RegionShuffled(_)
        | MagicEventKind::RegionReordered(_)
        | MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_)
        | MagicEventKind::DamageDealt(_)
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::LifeChanged { .. }
        | MagicEventKind::SpeedChanged { .. }
        | MagicEventKind::InherentAbilityRemoved { .. }
        | MagicEventKind::TurnUsageChanged { .. }
        | MagicEventKind::RulesHistoryChanged { .. }
        | MagicEventKind::RulesHistoryAppended { .. }
        | MagicEventKind::FailedDrawAttemptsChanged { .. }
        | MagicEventKind::PlayerDesignationsChanged { .. }
        | MagicEventKind::ObjectDesignationsChanged { .. }
        | MagicEventKind::ParticipationChanged { .. }
        | MagicEventKind::TeamParticipationChanged { .. }
        | MagicEventKind::PermanentChanged { .. }
        | MagicEventKind::ObjectInformationCaptured(_)
        | MagicEventKind::StackChoicesChanged { .. }
        | MagicEventKind::SpellControllerChanged { .. }
        | MagicEventKind::DamageChanged { .. }
        | MagicEventKind::ObjectCounterChanged { .. }
        | MagicEventKind::ComponentOwnerChanged { .. }
        | MagicEventKind::ObjectKnowledgeGranted { .. }
        | MagicEventKind::PlayerCounterChanged { .. }
        | MagicEventKind::TeamCounterChanged { .. }
        | MagicEventKind::PriorityChanged { .. }
        | MagicEventKind::DayNightChanged { .. }
        | MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::TurnChanged { .. }
        | MagicEventKind::CombatChanged { .. }
        | MagicEventKind::PendingTriggersChanged { .. }
        | MagicEventKind::StackResolvingChanged { .. }
        | MagicEventKind::FlowStatusChanged { .. }
        | MagicEventKind::ExecutionChanged { .. }
        | MagicEventKind::SchedulerChanged { .. }
        | MagicEventKind::MatchStatusChanged { .. } => {}
    }
}

pub(super) fn invalidate_effects(
    state: &mut MagicState,
    game: GameInstanceId,
    reason: CharacteristicIndexDirtyReason,
) {
    state.invalidate_proposal_effect_index_in(game);
    state.invalidate_conditional_duration_effect_index_in(game);
    state.invalidate_created_watcher_index_in(game);
    state.invalidate_characteristic_effect_index_for(game, reason);
}
