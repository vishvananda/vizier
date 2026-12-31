//! Place public rows through the production transition and intrinsic cost binder.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    RootBinder, Row, SemanticSetup, SimulationError, designations, foretell,
    reconstruct_object_placement, root_designations, set_row_face, setup_error,
};
use crate::{
    SemanticObjectReference,
    state::{MagicEventKind, RegionPlacement, ZoneChangeRequest},
};
use vizier_core::ObjectId;

/// Places `witness` as the row describes, returning the placed object.
pub(super) fn place(
    setup: &mut SemanticSetup,
    row: Row<'_>,
    witness: ObjectId,
    locations: &crate::SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<ObjectId, SimulationError> {
    let engine = setup.engine();
    let placement = reconstruct_object_placement(
        engine,
        row,
        witness,
        locations,
        binder,
        Some(SemanticObjectReference::Present(row.handle)),
    )?;
    let request = ZoneChangeRequest::move_to(
        witness,
        engine.state.active_game_id(),
        placement.location,
        RegionPlacement::Top,
        placement.role,
    )
    .with_counters(placement.counters)
    .with_restoration();
    let mut batch = engine
        .construction_batch(&[request])
        .map_err(|_| SimulationError::Construction)?;
    batch.transitions[0].successors[0]
        .object
        .keyword_counter_stamps = placement.keyword_counter_stamps;
    foretell::restore(
        engine,
        row,
        &mut batch.transitions[0].successors[0].object,
        binder,
    )?;
    let object = batch.transitions[0].successors[0].object.id;
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .map_err(setup_error)?;
    // A designation on this object may name its own current incarnation.
    if binder.objects.insert(row.handle, object).is_some() {
        return Err(SimulationError::InvalidObservation);
    }
    set_row_face(setup, row, object)?;
    let immediate = designations::before_abilities(&row.designations, binder);
    let designations = root_designations(setup.engine(), &immediate, binder, None)?;
    if !designations.is_empty() {
        setup
            .stage(vec![MagicEventKind::ObjectDesignationsChanged {
                object,
                before: crate::state::SharedDesignationSet::new(),
                after: designations.into(),
            }])
            .map_err(setup_error)?;
    }
    Ok(object)
}
