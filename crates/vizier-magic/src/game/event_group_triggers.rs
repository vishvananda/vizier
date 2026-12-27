//! Rule 603.2c: one trigger of a "one or more" ability for a group that the
//! engine commits as several events of one change: counters on several
//! permanents, fights, created tokens, other permanents that enter, the dice of one
//! roll and the losses of life of several players.
//!
//! Work: one pass over the triggers that the change added, and one move of
//! each value that a later event adds.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use vizier_content_magic::{
    AbilityZone, ObjectAct, PlayerAction, TriggerEventKind, TriggerObservationCondition,
    TriggerSubject,
};
use vizier_core::EventSeq;

use super::EngineFault;
use super::triggers::ObservedTrigger;
use crate::state::{GameInt, ObjectReference, TypedValue};

/// One ability of one source in the change.
struct Group {
    /// The first event that it triggered for.
    first: EventSeq,
    /// The last event whose values it took.
    taken: EventSeq,
    /// Where its triggers are. A rule about triggers can make more than one.
    kept: Vec<usize>,
}

/// The triggers of the first event of a group stay, and take the members and
/// amounts of the later events. `from` is the number of triggers before the
/// change. `payer` gives the number of the mana activation that tapped for an
/// event, so that the taps of two activations stay two groups.
pub(super) fn merge(
    triggers: &mut Vec<ObservedTrigger>,
    from: usize,
    payer: impl Fn(EventSeq) -> usize,
) -> Result<(), EngineFault> {
    if triggers.len() <= from + 1 {
        return Ok(());
    }
    let mut groups = HashMap::new();
    for observed in triggers.split_off(from) {
        if !spans_events(&observed) {
            triggers.push(observed);
            continue;
        }
        match groups.entry((
            observed.source.clone(),
            observed.ability.id,
            counted_permanent(&observed),
            taps(&observed).then(|| payer(observed.caused_by)),
        )) {
            Entry::Vacant(slot) => {
                slot.insert(Group {
                    first: observed.caused_by,
                    taken: observed.caused_by,
                    kept: vec![triggers.len()],
                });
                triggers.push(observed);
            }
            Entry::Occupied(mut slot) => {
                let group = slot.get_mut();
                if observed.caused_by == group.first {
                    group.kept.push(triggers.len());
                    triggers.push(observed);
                } else if observed.caused_by != group.taken {
                    group.taken = observed.caused_by;
                    for index in &group.kept {
                        add(&mut triggers[*index].captured, &observed.captured)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// The described permanent of a trigger on the counters of every kind, which
/// has one trigger for each permanent (rule 603.2c).
fn counted_permanent(observed: &ObservedTrigger) -> Option<ObjectReference> {
    let grouped = observed
        .ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.subject == TriggerSubject::SimultaneousMatching);
    (any_counters(observed) && !grouped)
        .then(|| {
            observed.captured.iter().find_map(|value| {
                if let TypedValue::Object(object) = value {
                    Some(object.clone())
                } else {
                    None
                }
            })
        })
        .flatten()
}

fn taps(observed: &ObservedTrigger) -> bool {
    observed
        .ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.event == TriggerEventKind::PermanentTapped)
}

fn any_counters(observed: &ObservedTrigger) -> bool {
    observed.ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::AnyCountersPlaced
            || trigger.event == TriggerEventKind::AnyCountersRemoved
    })
}

fn spans_events(observed: &ObservedTrigger) -> bool {
    // Counters of several kinds are several events of one change, and so are
    // the losses of life of several players.
    any_counters(observed)
        || observed.ability.trigger.as_ref().is_some_and(|trigger| {
            matches!(
                trigger.observation_condition,
                Some(TriggerObservationCondition::LifeLostExactly(_))
            ) ||
            // A trigger on a result has one trigger for each die (rule 706).
            trigger.event == TriggerEventKind::PlayerAction(PlayerAction::RollDie)
                && !observed
                    .captured
                    .iter()
                    .any(|value| matches!(value, TypedValue::Integer(_)))
                || trigger.subject == TriggerSubject::SimultaneousMatching
                    && (trigger.watches_counters()
                        || trigger.event == TriggerEventKind::ObjectAct(ObjectAct::Fights)
                        || trigger.event == TriggerEventKind::ZoneChange
                            && trigger.to_zone == Some(AbilityZone::Battlefield)
                        || trigger.event
                            == TriggerEventKind::PlayerAction(PlayerAction::CreateToken)
                        // One cost or one instruction can tap several.
                        || trigger.event == TriggerEventKind::PermanentTapped)
        })
}

/// Sum the amounts, or join the members.
fn add(kept: &mut Vec<TypedValue>, values: &[TypedValue]) -> Result<(), EngineFault> {
    if let ([TypedValue::Integer(total)], [TypedValue::Integer(more)]) =
        (kept.as_mut_slice(), values)
    {
        *total = GameInt::new(total.get().saturating_add(more.get()));
        return Ok(());
    }
    // The one permanent of a trigger is not a second member.
    if kept.as_slice() == values && matches!(values, [TypedValue::Object(_)]) {
        return Ok(());
    }
    // One permanent beside the count of its counters.
    if let (
        [TypedValue::Object(first), TypedValue::Integer(total)],
        [TypedValue::Object(second), TypedValue::Integer(more)],
    ) = (kept.as_mut_slice(), values)
        && first == second
    {
        *total = GameInt::new(total.get().saturating_add(more.get()));
        return Ok(());
    }
    let members = |value: &TypedValue| matches!(value, TypedValue::Object(_));
    if kept.iter().all(members) && values.iter().all(members) {
        if kept.len() + values.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return Err(EngineFault::ProgramEvaluation);
        }
        kept.extend_from_slice(values);
        return Ok(());
    }
    // Another value, such as the player who acted, is the same for each event.
    if kept.as_slice() == values {
        return Ok(());
    }
    Err(EngineFault::ProgramEvaluation)
}
