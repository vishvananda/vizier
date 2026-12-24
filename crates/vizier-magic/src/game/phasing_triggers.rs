//! A permanent that observes its own phasing (rules 702.26b and 702.26c).
//!
//! Each status change is one committed event of one permanent, and only that
//! permanent observes it, so permanents that phase together need no order.
//! The work is one reading of that permanent's abilities.

use vizier_content_magic::{
    AbilityKind, AbilityTrait, AbilityZone, TriggerEventKind, TriggerSubject,
};
use vizier_core::{EventSeq, ObjectId};

use super::EngineFault;
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use crate::state::{MagicState, ObjectReference};

pub(super) fn collect(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    (object, phased_out): (ObjectId, bool),
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let Some(source) = state.objects().get(object) else {
        return Ok(());
    };
    let context = state
        .active_or_enclosing_flow(source.game)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    let query = queries
        .for_flow(state, context.address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let reference = ObjectReference::Live(object);
    // Phasing out looks back (rule 603.10b): the abilities are those that the
    // permanent had as it left.
    let (event, abilities, controller) = if phased_out {
        let Some(ObjectReference::LastKnown(snapshot)) =
            crate::state::object_information::for_reference(state, &reference)
        else {
            return Err(EngineFault::Characteristics);
        };
        let information = state
            .last_known
            .get(snapshot)
            .ok_or(EngineFault::Characteristics)?;
        (
            TriggerEventKind::PhasesOut,
            information.characteristics.abilities.clone(),
            information.characteristics.controller,
        )
    } else {
        let current = query
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        (
            TriggerEventKind::PhasesIn,
            current.abilities.clone(),
            current.controller,
        )
    };
    let controller = controller.ok_or(EngineFault::TriggerPlayer)?;
    for ability in query
        .ability_instances(object, &abilities, |ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observes(event) && trigger.subject == TriggerSubject::Source
            })
        })
        .map_err(|_| EngineFault::Characteristics)?
    {
        if ability.kind != AbilityKind::Triggered
            || !ability.traits.contains(&AbilityTrait::TriggeredAbility)
            || ability.programs.resolution.is_none()
            || !ability
                .active_zones
                .zones
                .contains(&AbilityZone::Battlefield)
        {
            continue;
        }
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: reference.clone(),
            controller,
            caused_by,
            captured: Vec::new(),
        });
    }
    Ok(())
}
