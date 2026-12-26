//! Catalog-aware admission of committed events during untrusted replay.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{CommittedEvent, EventApplyError, MagicEventKind, MagicState};

pub(crate) fn validate_pinned_event(
    state: &MagicState,
    event: &CommittedEvent,
    catalog: &vizier_content_magic::DefinitionCatalog,
) -> Result<(), EventApplyError> {
    match &event.kind {
        MagicEventKind::RoomDoorsUnlocked { room, .. } => {
            let object = state
                .objects()
                .get(*room)
                .ok_or(EventApplyError::UnknownObject)?;
            if super::room_doors::room_faces(object, catalog).is_none() {
                return Err(EventApplyError::Precondition);
            }
            Ok(())
        }
        MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. }
        | MagicEventKind::OpeningHandChanged { .. }
        | MagicEventKind::GameInstanceCreated(_)
        | MagicEventKind::GameInstanceStatusChanged { .. }
        | MagicEventKind::DayNightChanged { .. }
        | MagicEventKind::RegionShuffled(_)
        | MagicEventKind::RegionReordered(_)
        | MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_)
        | MagicEventKind::RegenerationShieldUsed { .. }
        | MagicEventKind::DamageDealt(_)
        | MagicEventKind::CardsDrawn { .. }
        | MagicEventKind::ZoneChanged(_)
        | MagicEventKind::ObjectsMerged { .. }
        | MagicEventKind::ObjectCreated { .. }
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::LifeChanged { .. }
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
        | MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::CardSpecialized(_)
        | MagicEventKind::StackChoicesChanged { .. }
        | MagicEventKind::SpellControllerChanged { .. }
        | MagicEventKind::DamageChanged { .. }
        | MagicEventKind::ObjectCounterChanged { .. }
        | MagicEventKind::ComponentOwnerChanged { .. }
        | MagicEventKind::ObjectKnowledgeGranted { .. }
        | MagicEventKind::PlayerCounterChanged { .. }
        | MagicEventKind::TeamCounterChanged { .. }
        | MagicEventKind::EffectCreated(_)
        | MagicEventKind::EffectRemoved { .. }
        | MagicEventKind::EffectChanged { .. }
        | MagicEventKind::RelationCreated(_)
        | MagicEventKind::RelationRemoved { .. }
        | MagicEventKind::PriorityChanged { .. }
        | MagicEventKind::TurnChanged { .. }
        | MagicEventKind::CombatChanged { .. }
        | MagicEventKind::PendingTriggersChanged { .. }
        | MagicEventKind::StackResolvingChanged { .. }
        | MagicEventKind::FlowStatusChanged { .. }
        | MagicEventKind::ExecutionChanged { .. }
        | MagicEventKind::SchedulerChanged { .. }
        | MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::MatchStatusChanged { .. }
        | MagicEventKind::InherentAbilityRemoved { .. }
        | MagicEventKind::SpeedChanged { .. } => Ok(()),
    }
}
