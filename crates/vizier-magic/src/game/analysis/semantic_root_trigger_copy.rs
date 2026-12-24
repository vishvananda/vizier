//! Reconstruct an explicitly copied trigger without observing another event.
use super::{
    MagicEventKind, ObjectId, RegionPlacement, RootBinder, SemanticSetup, SimulationError,
    setup_error,
};

pub(super) fn announce(
    setup: &mut SemanticSetup,
    references: &super::super::SemanticObjectReferences,
    binder: &mut RootBinder<'_>,
) -> Result<ObjectId, SimulationError> {
    let engine = setup.engine();
    let object = engine
        .state
        .objects()
        .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| SimulationError::WorkBudget)?[0];
    let ability = super::super::reconstruct_triggered_occurrence(
        engine,
        references,
        object,
        engine.state.next_trigger,
        true,
        binder,
    )?;
    setup
        .stage(vec![MagicEventKind::ObjectCreated {
            object: Box::new(crate::game::stack_object::ability(
                &engine.state,
                object,
                ability,
            )),
            placement: RegionPlacement::Top,
        }])
        .map_err(setup_error)?;
    Ok(object)
}
