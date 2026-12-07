//! Observe a stack object's newly chosen targets after the announcement or
//! target change has committed. Ward captures the opponent's stack object;
//! an unrestricted source trigger captures the targeted permanent itself.

#[path = "targeted_subject_triggers.rs"]
mod subjects;
use std::collections::BTreeSet;

use vizier_content_magic::{
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use crate::state::{
    CommittedEvent, MagicEventKind, MagicState, ObjectReference, ObjectRole, StackChoices,
    TargetRef, TypedValue,
};

pub(super) struct TargetingObservation {
    pub(super) stack: ObjectId,
    pub(super) controller: PlayerId,
    pub(super) targets: BTreeSet<ObjectId>,
}

fn new_targets(choices: &StackChoices, before: Option<&StackChoices>) -> BTreeSet<ObjectId> {
    let previous = before
        .into_iter()
        .flat_map(StackChoices::targets)
        .filter_map(|target| match target {
            TargetRef::Object(object) => Some(*object),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    choices
        .targets()
        .filter_map(|target| match target {
            TargetRef::Object(object) if !previous.contains(object) => Some(*object),
            _ => None,
        })
        .collect()
}

fn observation(
    object: &crate::state::ObjectState,
    before: Option<&StackChoices>,
) -> Option<TargetingObservation> {
    let (controller, choices) = match &object.role {
        ObjectRole::Spell(spell) => (spell.controller, &spell.choices),
        ObjectRole::StackAbility(ability) => (ability.controller, &ability.choices),
        _ => return None,
    };
    let targets = new_targets(choices, before);
    (!targets.is_empty()).then_some(TargetingObservation {
        stack: object.id,
        controller,
        targets,
    })
}

pub(super) fn observations(
    state: &MagicState,
    event: &MagicEventKind,
) -> Vec<TargetingObservation> {
    match event {
        MagicEventKind::ZoneChanged(batch) => batch
            .transitions
            .iter()
            .flat_map(|transition| &transition.successors)
            .filter_map(|successor| observation(&successor.object, None))
            .collect::<Vec<_>>(),
        MagicEventKind::ObjectCreated { object, .. } => {
            observation(object, None).into_iter().collect()
        }
        MagicEventKind::StackChoicesChanged { object, before, .. } => state
            .objects()
            .get(*object)
            .and_then(|stack| observation(stack, Some(before)))
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

pub(super) fn collect(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let observations = observations(state, &event.kind);
    for observed in observations {
        let Some(stack) = state.objects().get(observed.stack) else {
            continue;
        };
        let flow = state
            .active_or_enclosing_flow(stack.game)
            .ok_or(EngineFault::ZoneTriggerRegion)?;
        let query = RulesQuery::for_flow(state, flow.address(), pack, rules)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        subjects::collect(query, &observed.targets, event, output)?;
        for &target in &observed.targets {
            collect_target(query, &observed, target, event, output)?;
        }
    }
    Ok(())
}

fn collect_target(
    query: RulesQuery<'_>,
    observed: &TargetingObservation,
    target: ObjectId,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let Some(object) = query.object(target) else {
        return Ok(());
    };
    if !matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
        return Ok(());
    }
    let current = query
        .current_characteristics(target)
        .map_err(|_| EngineFault::Characteristics)?;
    let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
    for ability in current
        .abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
        .filter(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observes(TriggerEventKind::BecomesTarget)
                    && trigger.subject == TriggerSubject::Source
            })
        })
    {
        let trigger = ability
            .trigger
            .as_ref()
            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        if trigger.event != TriggerEventKind::BecomesTarget
            || trigger.subject != TriggerSubject::Source
            || trigger.source_tap_condition != SourceTapCondition::Any
            || trigger.object_filter.is_some()
            || trigger.condition_program.is_some()
        {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
        let subject = match trigger.controller_scope {
            TriggerControllerScope::Any => target,
            TriggerControllerScope::OpponentOfSourceController => {
                if !query.players_are_opponents(controller, observed.controller) {
                    continue;
                }
                observed.stack
            }
            TriggerControllerScope::SourceController => {
                if observed.controller != controller
                    || !super::targeting_history::matches(
                        query,
                        target,
                        trigger.observation_condition.as_ref(),
                    )
                {
                    continue;
                }
                target
            }
            TriggerControllerScope::AttachedController | TriggerControllerScope::ChosenPlayer => {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
        };
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: ObjectReference::Live(target),
            controller,
            caused_by: event.sequence,
            captured: vec![TypedValue::Object(ObjectReference::Live(subject))],
        });
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn a_target_changed_to_a_new_object_is_observed_once() {
        let first = ObjectId::from_parts(1, 1);
        let second = ObjectId::from_parts(2, 1);
        let before = StackChoices {
            target_groups: vec![crate::state::TargetGroup {
                occurrence: crate::state::TargetOccurrenceId(0),
                restriction: crate::state::TargetSpecId(0),
                targets: vec![TargetRef::Object(first)],
            }],
            ..StackChoices::default()
        };
        let mut after = before.clone();
        after.target_groups[0].targets = vec![TargetRef::Object(second), TargetRef::Object(second)];
        assert_eq!(new_targets(&after, Some(&before)), BTreeSet::from([second]));
        assert!(new_targets(&before, Some(&before)).is_empty());
    }
}
