use super::super::command::faulted;
use super::super::resolve::{InstantResolutionEffects, start_resolving};
use super::super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use super::{Choice, ChoiceMode, Progress, progress};
use vizier_core::ObjectId;

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    chosen: &[ObjectId],
) -> MagicOutcome {
    let ChoiceMode::MoveAny {
        destination,
        marker,
    } = choice.mode
    else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !matches!(progress(choice, chosen), Some(Progress::FinishMoveAny)) {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let marker_index = chosen.iter().position(|object| *object == marker);
    let (moved, ordered) = marker_index.map_or((chosen, &[][..]), |index| {
        (&chosen[..index], &chosen[index + 1..])
    });
    let query = engine.rules_query();
    let plan = match super::surveil_plan(
        query,
        stack_object,
        choice.controller,
        destination,
        super::SurveilSelection {
            requested: u64::from(choice.count),
            top: &choice.top,
            moved,
            ordered,
        },
    ) {
        Ok(plan) => plan,
        Err(error) => return faulted(error),
    };
    let mut mutations = plan.before;
    let requests = plan
        .zone_change_batches
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    if matches!(
        query.object(stack_object).map(|object| &object.role),
        Some(crate::state::ObjectRole::Spell(_))
    ) {
        mutations.insert(0, start_resolving(engine, stack_object));
    }
    match query.object(stack_object).map(|object| &object.role) {
        Some(crate::state::ObjectRole::Spell(_)) => engine.finish_instant(
            meta,
            stack_object,
            InstantResolutionEffects {
                mutations,
                after: plan.after,
                before_zone_change_batches: (!requests.is_empty())
                    .then_some(requests)
                    .into_iter()
                    .collect(),
                ..InstantResolutionEffects::default()
            },
        ),
        Some(crate::state::ObjectRole::StackAbility(_)) => engine.finish_stack_ability_reorder(
            meta,
            stack_object,
            mutations,
            Vec::new(),
            requests,
            plan.after,
        ),
        _ => faulted(EngineFault::StackObject),
    }
}

#[cfg(test)]
pub(super) fn assert_surveil_choice_sequences() {
    tests::surveil_choice_selects_subset_then_orders_remainder();
}

#[cfg(test)]
mod tests {
    use super::super::progress_move_any;
    use super::*;

    pub(super) fn surveil_choice_selects_subset_then_orders_remainder() {
        let first = ObjectId::from_parts(1, 1);
        let second = ObjectId::from_parts(2, 1);
        let third = ObjectId::from_parts(3, 1);
        let marker = ObjectId::from_parts(4, 1);
        let top = [first, second, third];
        assert!(matches!(
            progress_move_any(&top, &[], marker),
            Some(Progress::MoveAny(candidates)) if candidates == [first, second, third, marker]
        ));
        assert!(matches!(
            progress_move_any(&top, &[second, marker], marker),
            Some(Progress::Order(candidates)) if candidates == [first, third]
        ));
        assert!(matches!(
            progress_move_any(&top, &[second, marker, third], marker),
            Some(Progress::FinishMoveAny)
        ));
        assert!(matches!(
            progress_move_any(&top, &[first, second, third], marker),
            Some(Progress::FinishMoveAny)
        ));
        assert!(progress_move_any(&top, &[second, second], marker).is_none());
        assert!(progress_move_any(&top, &[marker, marker], marker).is_none());
    }
}
