use vizier_core::ObjectId;

use super::super::command::faulted;
use super::super::in_flight::InFlightAction;
use super::super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use super::{Choice, Progress, continue_choice, finish_with_bottom, scry_progress};

#[cfg(test)]
#[path = "library_top_scry_tests.rs"]
pub(in crate::game) mod tests;

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    bottom: &[ObjectId],
    top: &[ObjectId],
) -> MagicOutcome {
    let mut order = bottom.to_vec();
    order.extend_from_slice(top);
    finish_with_bottom(engine, meta, stack_object, choice, &order, bottom.len())
}

pub(super) fn finish_suspended(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<ObjectId>,
    chosen: &[ObjectId],
    in_flight: &mut InFlightAction,
    choice: &Choice,
) -> MagicOutcome {
    let Some(progress) = scry_progress(choice, stack_object, chosen) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    match progress {
        Progress::ScryBottom(candidates) => {
            if selected.is_none_or(|object| object == stack_object) {
                let bottom = chosen;
                let remaining = choice
                    .top
                    .iter()
                    .copied()
                    .filter(|object| !bottom.contains(object))
                    .collect::<Vec<_>>();
                if remaining.len() <= 1 {
                    return finish(engine, meta, stack_object, choice, bottom, &remaining);
                }
                let mut chosen = chosen.to_vec();
                chosen.push(stack_object);
                return continue_choice(
                    engine,
                    stack_object,
                    choice.controller,
                    remaining,
                    chosen,
                    in_flight,
                );
            }
            let Some(selected) = selected.filter(|object| candidates.contains(object)) else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            let mut bottom = chosen.to_vec();
            bottom.push(selected);
            if bottom.len() == choice.top.len() {
                return finish(engine, meta, stack_object, choice, &bottom, &[]);
            }
            let mut candidates = choice
                .top
                .iter()
                .copied()
                .filter(|object| !bottom.contains(object))
                .collect::<Vec<_>>();
            candidates.push(stack_object);
            continue_choice(
                engine,
                stack_object,
                choice.controller,
                candidates,
                bottom,
                in_flight,
            )
        }
        Progress::ScryTop(candidates) => {
            let Some(selected) = selected.filter(|object| candidates.contains(object)) else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            let mut chosen = chosen.to_vec();
            chosen.push(selected);
            let Some(marker) = chosen.iter().position(|object| *object == stack_object) else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            let remaining = choice
                .top
                .iter()
                .copied()
                .filter(|object| !chosen.contains(object))
                .collect::<Vec<_>>();
            if remaining.len() <= 1 {
                let bottom = chosen[..marker].to_vec();
                let mut top = chosen[marker + 1..].to_vec();
                top.extend(remaining);
                return finish(engine, meta, stack_object, choice, &bottom, &top);
            }
            continue_choice(
                engine,
                stack_object,
                choice.controller,
                remaining,
                chosen,
                in_flight,
            )
        }
        _ => faulted(EngineFault::InvalidInFlightCursor),
    }
}
