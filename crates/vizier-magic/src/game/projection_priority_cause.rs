#![forbid(clippy::wildcard_enum_match_arm)]

use super::super::{MagicEngine, PriorityGrantCause};
use crate::state::{ExecutionState, MagicEventKind, ObjectRole};

impl MagicEngine {
    /// Derives the presentation cause at a committed boundary. Private
    /// checkpoint decoders use this only for older journal-bearing records.
    #[doc(hidden)]
    #[must_use]
    pub fn priority_grant_cause_from(
        events: &[crate::state::CommittedEvent],
    ) -> PriorityGrantCause {
        let mut cause = PriorityGrantCause::ActionCommitted;
        for event in events {
            Self::advance_priority_grant_cause(&mut cause, &event.kind);
            if matches!(cause, PriorityGrantCause::ObjectResolved) {
                return cause;
            }
        }
        cause
    }

    #[inline]
    pub(in crate::game) fn advance_priority_grant_cause(
        cause: &mut PriorityGrantCause,
        kind: &MagicEventKind,
    ) {
        if matches!(*cause, PriorityGrantCause::ObjectResolved) {
            return;
        }
        match kind {
            MagicEventKind::StackResolvingChanged {
                before: Some(_),
                after: None,
                ..
            } => *cause = PriorityGrantCause::ObjectResolved,
            MagicEventKind::ZoneChanged(batch) if stack_changed(batch) => {
                *cause = PriorityGrantCause::StackChanged;
            }
            MagicEventKind::ExecutionChanged { before, after, .. }
                if matches!(before.as_ref(), ExecutionState::AwaitingDecision { .. })
                    && matches!(after.as_ref(), ExecutionState::Ready)
                    && !matches!(*cause, PriorityGrantCause::StackChanged) =>
            {
                *cause = PriorityGrantCause::DecisionCompleted;
            }
            MagicEventKind::TurnChanged { .. }
                if matches!(*cause, PriorityGrantCause::ActionCommitted) =>
            {
                *cause = PriorityGrantCause::TurnBoundary;
            }
            MagicEventKind::DungeonProgressChanged { .. }
            | MagicEventKind::EvidenceCollected { .. }
            | MagicEventKind::Surveilled { .. }
            | MagicEventKind::KeywordActionPerformed { .. }
            | MagicEventKind::CardsLookedAt { .. }
            | MagicEventKind::RoomDoorsUnlocked { .. }
            | MagicEventKind::RoomFullyUnlocked { .. }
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
            | MagicEventKind::DamageDealt(_)
            | MagicEventKind::CardsDrawn { .. }
            | MagicEventKind::InherentAbilityRemoved { .. }
            | MagicEventKind::ObjectsMerged { .. }
            | MagicEventKind::ObjectCreated { .. }
            | MagicEventKind::ManaChanged { .. }
            | MagicEventKind::LifeChanged { .. }
            | MagicEventKind::SpeedChanged { .. }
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
            | MagicEventKind::RegenerationShieldUsed { .. }
            | MagicEventKind::EffectChanged { .. }
            | MagicEventKind::RelationCreated(_)
            | MagicEventKind::RelationRemoved { .. }
            | MagicEventKind::PriorityChanged { .. }
            | MagicEventKind::CombatChanged { .. }
            | MagicEventKind::PendingTriggersChanged { .. }
            | MagicEventKind::FlowStatusChanged { .. }
            | MagicEventKind::SchedulerChanged { .. }
            | MagicEventKind::MatchStatusChanged { .. }
            | MagicEventKind::StackResolvingChanged { .. }
            | MagicEventKind::ExecutionChanged { .. }
            | MagicEventKind::TurnChanged { .. }
            | MagicEventKind::ZoneChanged(_) => {}
        }
    }
}

fn stack_changed(batch: &crate::state::ZoneChangeBatch) -> bool {
    batch.transitions.iter().any(|transition| {
        matches!(
            transition.last_known.object.role,
            ObjectRole::Spell(_) | ObjectRole::StackAbility(_)
        ) || transition.successors.iter().any(|successor| {
            matches!(
                successor.object.role,
                ObjectRole::Spell(_) | ObjectRole::StackAbility(_)
            )
        })
    })
}
