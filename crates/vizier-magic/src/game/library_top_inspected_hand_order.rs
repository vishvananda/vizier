//! Order the exact remainder after the selected card has moved.
use vizier_content_magic::inspected_library_hand::Remainder;
use vizier_core::ObjectId;

use super::super::{Choice, ChoiceMode, continue_choice, faulted, move_one, reorder_event};
use super::{MagicCommandMeta, MagicEngine, MagicOutcome, selection_effects};
use crate::game::command::BoundaryPlan;
use crate::game::in_flight::InFlightAction;
use crate::game::resolve::{InstantResolutionEffects, resolving_mutations};
use crate::state::{ObjectReference, RulesSource};

pub(super) fn after_selection(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    choice: &Choice,
    selected: Option<ObjectId>,
    in_flight: &mut InFlightAction,
) -> MagicOutcome {
    let remaining = choice
        .top
        .iter()
        .copied()
        .filter(|card| Some(*card) != selected)
        .collect::<Vec<_>>();
    if remaining.len() <= 1 {
        // A zero or singleton remainder needs no order or entropy.
        return super::finish(engine, meta, stack, choice, selected);
    }
    let Some(selected) = selected else {
        return continue_choice(
            engine,
            stack,
            choice.controller,
            remaining,
            vec![stack],
            in_flight,
        );
    };
    let effects = match selection_effects(engine, stack, choice, Some(selected)) {
        Ok(effects) => effects,
        Err(error) => return faulted(error),
    };
    move_one::pause_with_plan(
        engine,
        in_flight.meta,
        stack,
        choice.controller,
        BoundaryPlan {
            before: effects.mutations,
            zone_change_batches: vec![effects.requests],
            ..BoundaryPlan::default()
        },
        remaining,
    )
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    choice: &Choice,
    order: &[ObjectId],
) -> MagicOutcome {
    let query = engine.rules_query();
    let mut effects = InstantResolutionEffects {
        mutations: resolving_mutations(engine, stack),
        ..InstantResolutionEffects::default()
    };
    let ChoiceMode::InspectedHand {
        remainder,
        selected_moved,
        ..
    } = choice.mode
    else {
        return faulted(super::EngineFault::InvalidInFlightCursor);
    };
    if remainder == Remainder::Graveyard(()) {
        match super::graveyard_requests(query, order.iter().copied()) {
            Ok(requests) => effects.requests = requests,
            Err(error) => return faulted(error),
        }
        if !selected_moved
            && let Err(error) =
                super::super::record_inspection(query, stack, choice, &mut effects.mutations)
        {
            return faulted(error);
        }
        return crate::game::library_top_exile::finish_resolution_instant(
            meta, stack, engine, effects,
        );
    }
    match reorder_event(query, choice, order, order.len()) {
        Ok(event) => effects.mutations.extend(event),
        Err(error) => return faulted(error),
    }
    if selected_moved {
        // The look and reveal were recorded before the move. Preserve only
        // the chooser's new positional knowledge after the reorder.
        match crate::game::knowledge::objects_mutation(
            query,
            &RulesSource::Object(ObjectReference::Live(stack)),
            choice.controller,
            order,
        ) {
            Ok(event) => effects.mutations.extend(event),
            Err(error) => return faulted(error),
        }
    } else if let Err(error) =
        super::super::record_inspection(query, stack, choice, &mut effects.mutations)
    {
        return faulted(error);
    }
    crate::game::library_top_exile::finish_resolution_instant(meta, stack, engine, effects)
}
