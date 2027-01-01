//! Which observers supply "that player" (CR 603.2, 603.7c). The player of an
//! event is the one who casts, draws, acts, gains or loses life, or activates,
//! the one whose step begins or who plays a land, the player a source
//! damages, or the controller of the object that moves. A program names that
//! player by role, and the observer stores it.

use super::trigger::NodeTrigger;
use crate::{
    TriggerCapture, TriggerEventKind, TriggerObservationCondition, TriggerSpec, TriggerSubject,
};

/// Whether every event of `trigger` supplies the player that "that player"
/// names. The work is linear in the events of one ability.
pub(super) fn supplied(trigger: &NodeTrigger) -> bool {
    let captures = trigger.captures.as_deref().unwrap_or_default();
    std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .all(|spec| {
            std::iter::once(spec.event)
                .chain(spec.additional_events.iter().copied())
                .all(|event| observer_supplies(spec, event, captures))
        })
}

fn observer_supplies(
    spec: &TriggerSpec,
    event: TriggerEventKind,
    captures: &[TriggerCapture],
) -> bool {
    let described = super::group_trigger::is_described(spec);
    let stored = crate::stored_event_values(event, spec.subject, captures, false, described).player;
    match event {
        // The stored player of a hit is its recipient. "That player" is that
        // recipient only where the source of the damage is the subject.
        TriggerEventKind::Damage if let TriggerSubject::MatchingDamage(watch) = spec.subject => {
            // The watch stores the damaged player, or for damage to the
            // controller the player who controls the source.
            watch.names_dealer_controller()
                || watch.stores_player()
                    && watch.players != vizier_content_magic::DamagedPlayers::Controller
        }
        TriggerEventKind::Damage => {
            matches!(
                spec.subject,
                TriggerSubject::Source
                    | TriggerSubject::SourceCombatDamage
                    | TriggerSubject::AttachedCombatDamageRecipient
                    | TriggerSubject::AttachedCreatureCombatDamage
            ) && matches!(
                spec.object_filter,
                Some(
                    crate::TargetSpecPredicate::Player | crate::TargetSpecPredicate::OpponentPlayer
                )
            )
        }
        TriggerEventKind::StepOrPhase
        | TriggerEventKind::LandPlayed
        | TriggerEventKind::AbilityActivated => stored,
        // The defending player of the attacker, or for a group the player who
        // attacks, where the event keeps it.
        TriggerEventKind::AttackersDeclared => {
            matches!(
                captures,
                [TriggerCapture::DefendingPlayer | TriggerCapture::AttackingPlayer]
            ) && stored
        }
        // Another observer collects a limited departure, and it stores no
        // player. The observer of a life change tests no observation.
        TriggerEventKind::ZoneChange
        | TriggerEventKind::LifeChange
        | TriggerEventKind::LifeGain => {
            spec.observation_condition.is_none()
                && crate::stores_player_on_request(event, spec.subject, captures)
        }
        TriggerEventKind::BecomesTarget => {
            crate::stores_player_on_request(event, spec.subject, captures)
        }
        TriggerEventKind::SpellCast
        | TriggerEventKind::SpellCopied
        | TriggerEventKind::DrawCard
        | TriggerEventKind::PlayerAction(_) => {
            !matches!(
                spec.observation_condition,
                Some(
                    TriggerObservationCondition::OnceEachTurn(_)
                        | TriggerObservationCondition::UseLimit(..)
                )
            ) && crate::stores_player_on_request(event, spec.subject, captures)
        }
        TriggerEventKind::DayNightChanged
        | TriggerEventKind::FinishVoting
        | TriggerEventKind::EvidenceCollected
        | TriggerEventKind::Reflexive
        | TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::CounterRemoved(_)
        | TriggerEventKind::CountersRemoved(_)
        | TriggerEventKind::AnyCountersRemoved
        | TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CounterPlaced(_)
        | TriggerEventKind::MiracleRevealed
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::TurnsFaceUp
        | TriggerEventKind::Transforms
        | TriggerEventKind::PhasesIn
        | TriggerEventKind::PhasesOut
        | TriggerEventKind::ObjectAct(_)
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes
        | TriggerEventKind::AttractionVisited
        | TriggerEventKind::BecomesMonstrous
        | TriggerEventKind::StateTrigger
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::PermanentTapped
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::BecomesUntapped
        | TriggerEventKind::ControllerChanged
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::ExertedAsAttacker
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::FinalChapterTriggered
        | TriggerEventKind::DungeonRoomEntered(_) => false,
    }
}
