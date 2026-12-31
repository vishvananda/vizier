//! Observe a stack object's newly chosen targets after the announcement or
//! target change has committed. Ward captures the opponent's stack object;
//! an unrestricted source trigger captures the targeted permanent itself.

#[path = "targeted_subject_triggers.rs"]
mod subjects;
use std::collections::BTreeSet;

use vizier_content_magic::{
    AbilityDefinition, SourceTapCondition, StackCauseKind, TriggerControllerScope,
    TriggerEventKind, TriggerObservationCondition, TriggerSubject,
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
    pub(super) players: BTreeSet<PlayerId>,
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

fn new_player_targets(choices: &StackChoices, before: Option<&StackChoices>) -> BTreeSet<PlayerId> {
    let players = |choices: &StackChoices| {
        choices
            .targets()
            .filter_map(|target| match target {
                TargetRef::Player(player) => Some(*player),
                TargetRef::Object(_) | TargetRef::Team(_) => None,
            })
            .collect::<BTreeSet<_>>()
    };
    let previous = before.map(players).unwrap_or_default();
    players(choices).difference(&previous).copied().collect()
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
    let players = new_player_targets(choices, before);
    (!targets.is_empty() || !players.is_empty()).then_some(TargetingObservation {
        stack: object.id,
        controller,
        targets,
        players,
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
    if !pack.has_ward_or_target_triggers() {
        return Ok(());
    }
    if !crate::state::verifying_memos()
        && state.instances.len() == 1
        && state
            .battlefield_trigger_mask(state.active_game_id(), pack.catalog(), rules)
            .is_some_and(|mask| {
                (mask & crate::state::battlefield_trigger_bits::WARD_OR_TARGET) == 0
            })
    {
        return Ok(());
    }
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
        // Both observers read triggered abilities of permanents in this game.
        if !crate::state::verifying_memos()
            && query.battlefield_trigger_mask().is_some_and(|mask| {
                (mask & crate::state::battlefield_trigger_bits::WARD_OR_TARGET) == 0
            })
        {
            continue;
        }
        subjects::collect(query, &observed, event, output)?;
        for &target in &observed.targets {
            collect_target(query, &observed, target, event, output)?;
        }
    }
    Ok(())
}

/// Whether the spell or ability that chose the target is one that this
/// observer of `source` describes (rule 603.2). A trigger that describes no
/// cause observes each spell and ability.
fn describes_cause(
    query: RulesQuery<'_>,
    observed: &TargetingObservation,
    source: ObjectId,
    controller: PlayerId,
    ability: &AbilityDefinition,
) -> Result<bool, EngineFault> {
    stack_cause_fits(
        query,
        (&ObjectReference::Live(observed.stack), observed.controller),
        (&ObjectReference::Live(source), controller),
        ability,
    )
}

/// Whether a spell or ability on the stack is one that this observer of
/// `source` describes as the cause of its event (rule 603.2).
pub(super) fn stack_cause_fits(
    query: RulesQuery<'_>,
    (stack, stack_controller): (&ObjectReference, PlayerId),
    (source, controller): (&ObjectReference, PlayerId),
    ability: &AbilityDefinition,
) -> Result<bool, EngineFault> {
    let Some(TriggerObservationCondition::StackCause {
        kind,
        controller: caused_by,
        spell,
    }) = ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.observation_condition.as_ref())
    else {
        return Ok(true);
    };
    let Some(object) = query.reference_object(stack) else {
        return Ok(false);
    };
    // What the description of the cause is about: the spell itself, or the
    // source of the ability.
    let described = match (kind, &object.role) {
        (StackCauseKind::Any, _) | (StackCauseKind::Spells, ObjectRole::Spell(_)) => stack,
        (StackCauseKind::Abilities, ObjectRole::StackAbility(state)) => &state.source,
        (StackCauseKind::Abilities, ObjectRole::InherentAbility(_)) if spell.is_none() => stack,
        (StackCauseKind::Spells | StackCauseKind::Abilities, _) => return Ok(false),
    };
    let cause_fits = match caused_by {
        TriggerControllerScope::Any => true,
        TriggerControllerScope::SourceController => stack_controller == controller,
        TriggerControllerScope::OpponentOfSourceController => {
            query.players_are_opponents(controller, stack_controller)
        }
        TriggerControllerScope::AttachedController | TriggerControllerScope::ChosenPlayer => {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
    };
    let Some(spell) = spell.as_deref() else {
        return Ok(cause_fits);
    };
    let vizier_content_magic::TargetPredicate::ObjectMatching {
        predicate, inputs, ..
    } = spell
    else {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    };
    let substitutions = super::text_words::ability_substitutions(query, source, ability.id);
    Ok(cause_fits
        && super::query::bound_predicate_holds(
            query,
            controller,
            Some(source),
            described,
            (predicate, inputs.as_slice()),
            &substitutions,
        ))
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
    let definitions = current.abilities.iter().copied().filter(|id| {
        query.pack.catalog().ability(*id).is_some_and(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observes(TriggerEventKind::BecomesTarget)
                    && trigger.subject == TriggerSubject::Source
            })
        })
    });
    // Each grant of one definition is an ability of its own (rule 113.2c),
    // and each ward triggers (rule 702.21a).
    let instances = vizier_engine::trigger::expand_instances(definitions, |id| {
        query
            .ability_instance_count(target, id, &current.abilities)
            .map_err(|_| EngineFault::Characteristics)
    })?;
    for ability in instances
        .into_iter()
        .filter_map(|id| query.pack.catalog().ability(id))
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
        let condition = trigger.observation_condition.as_ref();
        if super::targeting_history::was_targeted_before(query, target, condition) {
            continue;
        }
        let subject = match trigger.controller_scope {
            TriggerControllerScope::Any => {
                if !describes_cause(query, observed, target, controller, ability)? {
                    continue;
                }
                target
            }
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
                        controller,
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
        let subject = subjects::named_object(trigger, observed, subject);
        let mut captured = vec![TypedValue::Object(ObjectReference::Live(subject))];
        subjects::add_player(query, ability, observed.controller, &mut captured)?;
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: ObjectReference::Live(target),
            controller,
            caused_by: event.sequence,
            captured,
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
