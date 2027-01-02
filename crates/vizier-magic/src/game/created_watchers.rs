//! Created triggered abilities (rule 603.7) of an event that a collector
//! observes. The collector matches each one as it matches a printed ability,
//! with the source and the controller that the creation recorded (rules
//! 603.7d to 603.7f). The source can have left.
//!
//! Work: for each observed event, the armed watcher abilities and the
//! watchers of the event.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefinition, DefinitionCatalog, EventRole, TriggerControllerScope, TriggerEventKind,
    names_role,
};
use vizier_core::{CheckedI64, EventSeq, PlayerId};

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

    /// Whether the ability observes its own source and not another object.
    pub(in crate::game) fn watches_source(&self) -> bool {
        self.ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.subject == vizier_content_magic::TriggerSubject::Source
                && trigger.object_filter.is_none()
        })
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
    let mut observed = watched.then(|| ObservedTrigger {
        address: query.address(),
        ability: created.ability.clone(),
        source: created.source.clone(),
        controller: created.controller,
        caused_by,
        captured: active.map(TypedValue::Player).into_iter().collect(),
    });
    give_kept(&created.state.captured, observed.as_mut_slice());
    Ok(observed)
}

/// Marks the values that a watcher keeps of its creator. A rule value is
/// public, so the record keeps its shape in a player's view.
const KEPT_VALUES: RuleTag = RuleTag(70650);

/// What the payload names of its creator, for the record of the watcher (rule
/// 603.7c). The marker keeps these values apart from the object or the player
/// that the watcher observes, and from the values of the event. Another
/// creation of the same resolution can have captured values that this payload
/// does not name.
pub(in crate::game) fn kept_record(
    query: RulesQuery<'_>,
    payload: &AbilityDefinition,
    captures: &[ProgramCapture],
) -> Result<Vec<TypedValue>, EngineFault> {
    let mut record = Vec::new();
    for role in EventRole::KEPT {
        if !names_role(query.pack.catalog(), payload, role) {
            continue;
        }
        let value = captures
            .iter()
            .find_map(|capture| kept_value(role, capture))
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        if record.is_empty() {
            record.push(TypedValue::Rule(KEPT_VALUES));
        }
        record.push(value);
    }
    Ok(record)
}

fn kept_value(role: EventRole, capture: &ProgramCapture) -> Option<TypedValue> {
    let target = |tag| {
        if capture.tag == tag
            && let ProgramCaptureValue::Target(target) = &capture.value
        {
            Some(target)
        } else {
            None
        }
    };
    match role {
        EventRole::KeptObject => {
            if let TargetRef::Object(object) = target(vizier_rules::KEPT_OBJECT_CAPTURE)? {
                Some(TypedValue::Object(ObjectReference::Live(*object)))
            } else {
                None
            }
        }
        EventRole::KeptPlayer => {
            if let TargetRef::Player(player) = target(vizier_rules::KEPT_PLAYER_CAPTURE)? {
                Some(TypedValue::Player(*player))
            } else {
                None
            }
        }
        EventRole::KeptNumber => {
            if capture.tag == vizier_rules::KEPT_NUMBER_CAPTURE
                && let ProgramCaptureValue::Int(number) = &capture.value
            {
                Some(TypedValue::Integer(CheckedI64::new(*number)))
            } else {
                None
            }
        }
        EventRole::Player | EventRole::Object | EventRole::Amount | EventRole::Dealer => None,
    }
}

type Values<O, C> = [TypedValue<O, C>];

/// The values of the event or of the watched object, and after the marker
/// those that the creator kept.
pub(in crate::game) fn split_kept<O, C>(
    captured: &[TypedValue<O, C>],
) -> (&Values<O, C>, &Values<O, C>) {
    captured
        .iter()
        .position(|value| matches!(value, TypedValue::Rule(KEPT_VALUES)))
        .map_or((captured, &[]), |at| (&captured[..at], &captured[at + 1..]))
}

/// Whether the kept values are those that the payload names, in the order of
/// their roles.
pub(in crate::game) fn kept_fits<O, C>(
    catalog: &DefinitionCatalog,
    payload: &AbilityDefinition,
    kept: &[TypedValue<O, C>],
) -> bool {
    let mut named = EventRole::KEPT
        .into_iter()
        .filter(|role| names_role(catalog, payload, *role));
    kept.iter().all(|value| {
        named.next().is_some_and(|role| match role {
            EventRole::KeptObject => matches!(value, TypedValue::Object(_)),
            EventRole::KeptPlayer => matches!(value, TypedValue::Player(_)),
            EventRole::KeptNumber => matches!(value, TypedValue::Integer(_)),
            EventRole::Player | EventRole::Object | EventRole::Amount | EventRole::Dealer => false,
        })
    }) && named.next().is_none()
}

/// Give what the creator kept to each trigger that its watcher put on the
/// output.
pub(in crate::game) fn give_kept(captured: &[TypedValue], observed: &mut [ObservedTrigger]) {
    let (watched, kept) = split_kept(captured);
    if kept.is_empty() {
        return;
    }
    for trigger in observed {
        trigger
            .captured
            .extend(captured[watched.len()..].iter().cloned());
    }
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
        | TriggerEventKind::AbilityActivated
        | TriggerEventKind::BecomesUntapped => true,
        // Who controls an object is compared, so the watcher ends with the
        // first change that it observes.
        TriggerEventKind::ControllerChanged => once,
        TriggerEventKind::Damage
        | TriggerEventKind::PermanentTapped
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
