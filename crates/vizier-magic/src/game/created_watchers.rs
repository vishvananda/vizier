//! Created triggered abilities (rule 603.7) of an event that a collector
//! observes. The collector matches each one as it matches a printed ability,
//! with the source and the controller that the creation recorded (rules
//! 603.7d to 603.7f). The source can have left.
//!
//! Work: for each observed event, the armed watcher abilities and the
//! watchers of the event.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefinition, TriggerControllerScope, TriggerEventKind};
use vizier_core::{EventSeq, PlayerId};

use super::EngineFault;
use super::boundary::{BoundaryEdge, BoundaryTransition};
use super::evaluator::{ProgramCapture, ProgramCaptureValue};
use super::query::RulesQuery;
use super::schedule::CREATED_NEXT_SCHEDULE;
use super::triggers::ObservedTrigger;
use crate::state::{
    EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, RuleTag, RulesSource,
    ScheduledPart, TargetRef, TypedValue,
};

/// One armed created ability that observes an event of the asked kind.
pub(in crate::game) struct CreatedWatcher<'a> {
    pub(in crate::game) effect: EffectId,
    pub(in crate::game) state: &'a EffectState,
    pub(in crate::game) ability: &'a AbilityDefinition,
    pub(in crate::game) source: &'a ObjectReference,
    pub(in crate::game) controller: PlayerId,
}

impl CreatedWatcher<'_> {
    /// Whether the watcher fires for the next such event only (rule 603.7b).
    pub(in crate::game) fn once(&self) -> bool {
        matches!(
            self.state.kind,
            EffectKind::DelayedTrigger(ref delayed) if delayed.event_kind == CREATED_NEXT_SCHEDULE
        )
    }
}

/// The created abilities of this flow that observe `event`, in effect order.
/// The index gives the watchers of the event without a pass of the effects.
pub(in crate::game) fn watching(
    query: RulesQuery<'_>,
    event: TriggerEventKind,
) -> Result<Vec<CreatedWatcher<'_>>, EngineFault> {
    let definition = |ability| {
        query
            .pack
            .catalog()
            .ability(ability)
            .ok_or(EngineFault::AbilityDefinition)
    };
    let candidates = query.created_watcher_candidates(|ability| {
        Ok::<_, EngineFault>(
            definition(ability)?
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.observes(event)),
        )
    })?;
    let mut watchers = Vec::with_capacity(candidates.len());
    for id in candidates {
        let Some(effect) = query.effect(id) else {
            continue;
        };
        let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            return Err(EngineFault::EffectIdentity);
        };
        if effect.flow.is_some_and(|flow| flow != query.address().flow)
            || !query.duration_active(&effect.duration)
        {
            continue;
        }
        let RulesSource::Object(source) = &effect.source else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        watchers.push(CreatedWatcher {
            effect: id,
            state: effect,
            ability: definition(delayed.ability)?,
            source,
            controller: effect
                .controller
                .ok_or(EngineFault::UnsupportedTriggerEffect)?,
        });
    }
    Ok(watchers)
}

/// The trigger of a created watcher of the start of a step or phase, or
/// `None` when this start is not one that it watches (rule 603.2b). The
/// captures are those of a printed step trigger.
pub(in crate::game) fn step_trigger(
    query: RulesQuery<'_>,
    created: &CreatedWatcher<'_>,
    (part, active): (ScheduledPart, Option<PlayerId>),
    caused_by: EventSeq,
) -> Result<Option<ObservedTrigger>, EngineFault> {
    let trigger = created
        .ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    if trigger.condition_program.is_some() || !trigger.captures.is_empty() {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    let Some(step) = trigger.step else {
        return Err(EngineFault::ZoneTriggerMissingMetadata);
    };
    if !super::activation_timing::step_begins(step, part) {
        return Ok(None);
    }
    let watched = match trigger.controller_scope {
        TriggerControllerScope::Any => true,
        TriggerControllerScope::SourceController => active == Some(created.controller),
        TriggerControllerScope::OpponentOfSourceController => {
            active.is_some_and(|active| query.players_are_opponents(created.controller, active))
        }
        TriggerControllerScope::AttachedController | TriggerControllerScope::ChosenPlayer => {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
    };
    Ok(watched.then(|| ObservedTrigger {
        address: query.address(),
        ability: created.ability.clone(),
        source: created.source.clone(),
        controller: created.controller,
        caused_by,
        captured: active
            .map(TypedValue::Player)
            .into_iter()
            .chain(kept_number(created.state))
            .chain(kept_values(&created.state.captured).iter().cloned())
            .collect(),
    }))
}

/// Marks the permanent that a watcher keeps. A rule value is public, so the
/// record keeps its shape in a player's view.
pub(in crate::game) const KEPT_PERMANENT: RuleTag = RuleTag(70650);

/// A permanent that the creator targeted and the body names (rule 603.7c).
/// The marker keeps it apart from the object that a watcher observes alone,
/// which is the first value of its record.
pub(in crate::game) fn kept_permanent(capture: &ProgramCapture) -> Option<[TypedValue; 2]> {
    if capture.tag != vizier_rules::SCHEDULED_REFERENCE_CAPTURE {
        return None;
    }
    let ProgramCaptureValue::Target(TargetRef::Object(object)) = &capture.value else {
        return None;
    };
    Some([
        TypedValue::Rule(KEPT_PERMANENT),
        TypedValue::Object(ObjectReference::Live(*object)),
    ])
}

/// The player of the creator that a watcher observes, which is the first
/// value of its record (rule 603.7c).
pub(in crate::game) fn kept_player(capture: &ProgramCapture) -> Option<PlayerId> {
    if capture.tag != vizier_rules::SCHEDULED_REFERENCE_CAPTURE {
        return None;
    }
    let ProgramCaptureValue::Target(TargetRef::Player(player)) = &capture.value else {
        return None;
    };
    Some(*player)
}

/// The permanent that a watcher keeps for its body, with its marker.
pub(in crate::game) fn kept_values<O, C>(captured: &[TypedValue<O, C>]) -> &[TypedValue<O, C>] {
    if matches!(
        captured,
        [.., TypedValue::Rule(KEPT_PERMANENT), TypedValue::Object(_)]
    ) {
        &captured[captured.len() - 2..]
    } else {
        &[]
    }
}

/// The number that the creator kept with a watcher of a step.
fn kept_number(effect: &EffectState) -> Option<TypedValue> {
    effect
        .captured
        .iter()
        .find(|value| matches!(value, TypedValue::Integer(_)))
        .cloned()
}

/// Fire and remove each watcher of the next such step that this transition
/// begins. The work is linear in the watchers of steps, and for each one in
/// the boundaries of the transition.
pub(in crate::game) fn next_steps(
    query: RulesQuery<'_>,
    transition: &BoundaryTransition,
    caused_by: EventSeq,
    observed: &mut Vec<ObservedTrigger>,
    removals: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    for created in watching(query, TriggerEventKind::StepOrPhase)? {
        if !created.once() {
            continue;
        }
        for occurrence in &transition.occurrences {
            if occurrence.edge != BoundaryEdge::Start {
                continue;
            }
            let Some(trigger) = step_trigger(
                query,
                &created,
                (occurrence.part, occurrence.active_player),
                caused_by,
            )?
            else {
                continue;
            };
            observed.push(trigger);
            removals.push(MagicEventKind::EffectRemoved {
                effect: created.effect,
                before: Box::new(created.state.clone()),
            });
            break;
        }
    }
    Ok(())
}

/// Remove each watcher of the next declaration of attackers that observed
/// this one (rule 603.7b). The work is linear in the watchers of attacks, and
/// for each one in the observed triggers.
pub(in crate::game) fn next_attacks(
    query: RulesQuery<'_>,
    observed: &[ObservedTrigger],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    fired(query, TriggerEventKind::AttackersDeclared, observed)
}

/// Remove each watcher of the next activation that observed this one (rule
/// 603.7b). A cast removes its own watchers, so one that also watches casts is
/// gone here. Without an observed activation the work is one pass over the
/// observed triggers.
pub(in crate::game) fn next_activations(
    query: RulesQuery<'_>,
    observed: &[ObservedTrigger],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let event = TriggerEventKind::AbilityActivated;
    if observed.iter().any(|trigger| {
        trigger
            .ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.observes(event))
    }) {
        fired(query, event, observed)
    } else {
        Ok(Vec::new())
    }
}

/// The removal of each watcher that fires once for `event` and that gave one
/// of the observed triggers.
fn fired(
    query: RulesQuery<'_>,
    event: TriggerEventKind,
    observed: &[ObservedTrigger],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    Ok(watching(query, event)?
        .into_iter()
        .filter(|created| {
            created.once()
                && observed.iter().any(|trigger| {
                    trigger.ability.id == created.ability.id && trigger.source == *created.source
                })
        })
        .map(|created| MagicEventKind::EffectRemoved {
            effect: created.effect,
            before: Box::new(created.state.clone()),
        })
        .collect())
}

/// Whether a watcher of this event can exist. Nothing removes a watcher that
/// fires once of the events that answer `!once`.
pub(in crate::game) const fn collected(event: TriggerEventKind, once: bool) -> bool {
    match event {
        TriggerEventKind::ZoneChange
        | TriggerEventKind::SpellCast
        | TriggerEventKind::StepOrPhase
        | TriggerEventKind::AttackersDeclared
        | TriggerEventKind::AbilityActivated => true,
        TriggerEventKind::Damage
        | TriggerEventKind::PermanentTapped
        | TriggerEventKind::BecomesUntapped
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::LifeGain
        | TriggerEventKind::LifeChange => !once,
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
        | TriggerEventKind::BecomesMonstrous
        | TriggerEventKind::StateTrigger
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::LandPlayed
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::ControllerChanged
        | TriggerEventKind::BecomesTarget
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::DrawCard
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::ObjectAct(_)
        | TriggerEventKind::ExertedAsAttacker
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::SpellCopied
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::FinalChapterTriggered
        | TriggerEventKind::DungeonRoomEntered(_)
        | TriggerEventKind::PlayerAction(_)
        | TriggerEventKind::PhasesIn
        | TriggerEventKind::PhasesOut
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes
        | TriggerEventKind::AttractionVisited => false,
    }
}
