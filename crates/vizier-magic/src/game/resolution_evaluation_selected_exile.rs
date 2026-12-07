//! Stage a selected battlefield group and schedule return of exact arrivals.
//!
//! The owner is deliberately not wired to a published effect yet. A caller
//! must first prove the selected program and preserve its continuation across
//! replacement choices and recipient reconstruction.

use super::{Step, resolution_prefix, stage, stage_prepared};
use crate::game::command::BoundaryPlan;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CauseRef, Duration, EvaluationValue, ObjectReference, ObjectRole, ProgramEvaluation, TargetRef,
    TypedValue, ZoneKind,
};
use vizier_core::ObjectId;

pub(super) fn stage_selected_and_schedule(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
    action_objects: &[ObjectReference],
    action_ability: vizier_content_magic::AbilityDefId,
    cause: CauseRef,
) -> Result<Step, EngineFault> {
    let ability = view
        .stack_ability(object)
        .ok_or(EngineFault::AbilityDefinition)?;
    if view.pack.catalog().program(ability.program)
        != Some(&vizier_content_magic::selected_owned_nonland_exile_return_program())
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    if ability.definition != action_ability {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let linked = view
        .pack
        .catalog()
        .linked_ability_pair(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let delayed = view
        .pack
        .catalog()
        .ability(linked)
        .ok_or(EngineFault::AbilityDefinition)?;
    let delayed_program = delayed
        .programs
        .resolution
        .and_then(|id| view.pack.catalog().program(id))
        .ok_or(EngineFault::AbilityProgram)?;
    if *delayed_program != vizier_content_magic::captured_exile_set_return_to_battlefield_program()
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let Some(EvaluationValue::ObjectSet(selected)) = evaluation
        .continuation
        .state
        .captures
        .get(&vizier_rules::SELECTED_OBJECTS_CAPTURE)
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if selected.as_slice() != action_objects {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let selected = selected_live_references(selected)?;
    let query = view.rules_query();
    let land = view
        .pack
        .land_type()
        .ok_or(EngineFault::AbilityDefinition)?;
    let exile = view.location(ZoneKind::Exile, None);
    let mut moves = Vec::new();
    for id in &selected {
        let row = query
            .object(*id)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let characteristics = query
            .current_characteristics_shared(*id)
            .map_err(|_| EngineFault::Characteristics)?;
        let ObjectRole::Permanent(permanent) = &row.role else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        if permanent.phased_out
            || row.location != view.location(ZoneKind::Battlefield, None)
            || query.owner(*id) != Some(ability.controller)
            || characteristics.controller != Some(ability.controller)
            || characteristics.type_line.card_types.contains(&land)
            || ability.source == ObjectReference::Live(*id)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        if let Some(request) = super::super::zone_move::plan(
            query,
            &TargetRef::Object(*id),
            exile,
            ability.controller,
        )? {
            moves.push(request);
        }
    }
    let mut plan = resolution_prefix(view, object);
    if !moves.is_empty() {
        plan.zone_change_batches.push(moves);
    }
    let (state, mut initial, mut events) = stage(view, object, cause, plan)?;
    let arrivals = super::super::zone_move::captured_committed_arrivals(&events, &selected, exile)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let mut staged = view.clone();
    staged.state = state;
    let staged_ability = staged
        .stack_ability(object)
        .ok_or(EngineFault::AbilityDefinition)?;
    let source = staged_ability.source.clone();
    let controller = staged_ability.controller;
    let program = staged_ability.program;
    let id = staged
        .state
        .effects()
        .next_ids_with_limit(1, super::super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::EffectIdentity)?[0];
    let event = super::super::schedule::effect_event(
        &staged,
        id,
        super::super::schedule::DelayedTriggerSpec {
            source,
            controller,
            program,
            ability: linked,
            event_kind: super::super::schedule::NEXT_END_STEP_SCHEDULE,
            captured: arrivals.into_iter().map(TypedValue::Object).collect(),
            cancellation_cost: None,
            duration: Duration::Permanent,
        },
    );
    let next_cause = events
        .last()
        .map_or(cause, |event| CauseRef::Event(event.sequence));
    let (state, next_initial, next_events) = stage_prepared(
        &staged,
        object,
        next_cause,
        BoundaryPlan {
            before: vec![event],
            ..Default::default()
        },
    )?;
    initial.mutations.extend(next_initial.mutations);
    initial
        .mana_activations
        .extend(next_initial.mana_activations);
    events.extend(next_events);
    Ok(Step {
        state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    })
}

fn selected_live_references(selected: &[ObjectReference]) -> Result<Vec<ObjectId>, EngineFault> {
    if selected.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut seen = std::collections::BTreeSet::new();
    selected
        .iter()
        .map(|reference| match reference {
            ObjectReference::Live(id) if seen.insert(*id) => Ok(*id),
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => {
                Err(EngineFault::InvalidInFlightChoices)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_group_accepts_empty_and_distinct_live_but_refuses_stale_and_duplicates() {
        let one = ObjectId::from_parts(1, 1);
        let two = ObjectId::from_parts(2, 1);
        assert_eq!(
            selected_live_references(&[]).unwrap(),
            Vec::<ObjectId>::new()
        );
        assert_eq!(
            selected_live_references(&[ObjectReference::Live(one), ObjectReference::Live(two)])
                .unwrap(),
            vec![one, two]
        );
        assert!(
            selected_live_references(&[ObjectReference::Live(one), ObjectReference::Live(one)])
                .is_err()
        );
        assert!(
            selected_live_references(&[ObjectReference::LastKnown(
                crate::state::LastKnownId::from_index(0)
            )])
            .is_err()
        );
    }
}
