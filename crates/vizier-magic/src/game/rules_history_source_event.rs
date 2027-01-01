//! Locate the primitive captured by a history marker. Marker payloads are not
//! primitive evidence. Production links them through staged release events to
//! the original event; replay must capture after those releases, not earlier.

#![forbid(clippy::wildcard_enum_match_arm)]
use crate::recipient::history::MAX_HISTORY_RECORDS;
use crate::state::{CauseRef, CommittedEvent, MagicEventKind, PerformedKeywordAction, RulesSource};

pub(super) fn source_for_marker(
    events: &[CommittedEvent],
    index: usize,
) -> Option<&CommittedEvent> {
    let marker = events.get(index)?;
    if !matches!(
        marker.kind,
        MagicEventKind::RulesHistoryChanged { .. } | MagicEventKind::RulesHistoryAppended { .. }
    ) || marker.provenance.source != RulesSource::Rule(super::turn_history::RULES_HISTORY)
        || !events[..=index]
            .windows(2)
            .all(|pair| pair[0].sequence < pair[1].sequence)
    {
        return None;
    }
    let mut current = marker;
    for _ in 0..MAX_HISTORY_RECORDS {
        let parent = current
            .provenance
            .parent
            .or(match current.provenance.cause {
                CauseRef::Event(sequence) => Some(sequence),
                CauseRef::Command(_) | CauseRef::Rule(_) | CauseRef::Action(_) => None,
            })?;
        if parent >= current.sequence {
            return None;
        }
        let position = events[..index]
            .binary_search_by_key(&parent, |event| event.sequence)
            .ok()?;
        current = &events[position];
        if current.provenance.transaction != marker.provenance.transaction {
            return None;
        }
        if records_history(&current.kind) {
            return Some(current);
        }
    }
    None
}

pub(super) fn records_history(event: &MagicEventKind) -> bool {
    match event {
        MagicEventKind::DamageDealt(_)
        | MagicEventKind::CardsDrawn { .. }
        | MagicEventKind::ObjectCreated { .. }
        | MagicEventKind::ZoneChanged(_) => true,
        MagicEventKind::FaceStateChanged { before, after, .. } => {
            super::happenings::turns_face_up(before, after)
        }
        MagicEventKind::TurnChanged { before, after, .. } => before.turn != after.turn,
        MagicEventKind::CombatChanged { before, after, .. } => {
            after.is_none()
                || super::pair_history::declares_attacks(before.as_deref(), after.as_deref())
        }
        MagicEventKind::LifeChanged { before, after, .. } => after != before,
        MagicEventKind::PermanentChanged { before, after, .. } => {
            super::filtered_history::declares_attacker(before, after)
        }
        MagicEventKind::KeywordActionPerformed { action, .. } => match action {
            PerformedKeywordAction::Scry
            | PerformedKeywordAction::SearchLibrary
            | PerformedKeywordAction::Explore
            | PerformedKeywordAction::PlayLandFromExile
            | PerformedKeywordAction::PlayLandElsewhere
            | PerformedKeywordAction::TurnPermanentFaceUp
            | PerformedKeywordAction::LoseNoncreatureToOpponent
            | PerformedKeywordAction::LoseCreatureSpellToOpponent
            // History counts each die for a pack that asks, and each six.
            | PerformedKeywordAction::RollDie => true,
            PerformedKeywordAction::Proliferate
            | PerformedKeywordAction::RollHighestNatural
            | PerformedKeywordAction::RingTempts
            | PerformedKeywordAction::ManifestDread
            | PerformedKeywordAction::Clash
            | PerformedKeywordAction::WinClash
            | PerformedKeywordAction::PayCumulativeUpkeep
            | PerformedKeywordAction::DeclineCumulativeUpkeep
            | PerformedKeywordAction::BottomWhileScry
            | PerformedKeywordAction::Crew
            | PerformedKeywordAction::Saddle
            | PerformedKeywordAction::Enlist
            | PerformedKeywordAction::RollPlanarDie
            | PerformedKeywordAction::Connive
            | PerformedKeywordAction::Fight
            | PerformedKeywordAction::Evolve
            | PerformedKeywordAction::Teamwork
            | PerformedKeywordAction::Train
            | PerformedKeywordAction::PayEcho
            | PerformedKeywordAction::ChaosEnsues
            | PerformedKeywordAction::GiveGift
            | PerformedKeywordAction::Discover
            | PerformedKeywordAction::VisitAttraction
            | PerformedKeywordAction::Counter
            | PerformedKeywordAction::UsePlayPermission => false,
        },
        // A new record of a block.
        MagicEventKind::PlayerDesignationsChanged { before, after, .. } => {
            after.get(before.len()..).is_some_and(|new| {
                new.iter()
                    .any(|row| row.kind == super::combat_opponents::MARKER)
            })
        }
        MagicEventKind::Surveilled { requested, .. } => *requested > 0,
        MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::RoomDoorsUnlocked { .. }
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
        | MagicEventKind::InherentAbilityRemoved { .. }
        | MagicEventKind::ObjectsMerged { .. }
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::SpeedChanged { .. }
        | MagicEventKind::TurnUsageChanged { .. }
        | MagicEventKind::RulesHistoryChanged { .. }
        | MagicEventKind::RulesHistoryAppended { .. }
        | MagicEventKind::FailedDrawAttemptsChanged { .. }
        | MagicEventKind::ObjectDesignationsChanged { .. }
        | MagicEventKind::ParticipationChanged { .. }
        | MagicEventKind::TeamParticipationChanged { .. }
        | MagicEventKind::ObjectInformationCaptured(_)
        | MagicEventKind::CopyStateChanged { .. }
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
        | MagicEventKind::PendingTriggersChanged { .. }
        | MagicEventKind::StackResolvingChanged { .. }
        | MagicEventKind::FlowStatusChanged { .. }
        | MagicEventKind::ExecutionChanged { .. }
        | MagicEventKind::SchedulerChanged { .. }
        | MagicEventKind::MatchStatusChanged { .. } => false,
    }
}
