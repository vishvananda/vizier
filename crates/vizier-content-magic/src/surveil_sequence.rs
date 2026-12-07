//! Typed trailing-surveil sequence shared by rendering and recipient reconstruction.
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, RegionKind,
    ValueType,
};
#[must_use]
pub fn split_trailing_surveil(program: &Program) -> Option<(Program, u16)> {
    let prefix_len = program.operations.len().checked_sub(6)?;
    let [
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(controller),
        },
        Operation::ResolveRegion {
            out: graveyard,
            kind: RegionKind::Graveyard,
            owner: Some(graveyard_controller),
        },
        Operation::ConstInt { out: amount, value },
        Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop,
            inputs: inspect_inputs,
            continuation_slot: None,
            item_bound: inspect_bound,
        },
        Operation::ApplyAction {
            kind: ActionKind::ReorderRegionTop,
            inputs: reorder_inputs,
            continuation_slot: Some(0),
            item_bound: reorder_bound,
        },
        Operation::Return,
    ] = &program.operations[prefix_len..]
    else {
        return None;
    };
    let count = u16::try_from(*value).ok()?;
    if prefix_len == 0
        || program.kind != ProgramKind::Resolution
        || !program.parameters.contains(controller)
        || controller.value_type != ValueType::Player
        || graveyard_controller != controller
        || *inspect_inputs != [*controller, *controller, *amount]
        || *reorder_inputs != [*controller, *library, *amount, *graveyard]
        || count == 0
        || count > MAXIMUM_BOUNDED_ITEMS
        || *inspect_bound != count
        || *reorder_bound != count
        || !program
            .required_capabilities
            .contains(&Capability::CandidateSelection)
        || !program
            .required_capabilities
            .contains(&Capability::PlayerDecision)
        || !program
            .required_capabilities
            .contains(&Capability::RegionQuery)
        || !program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::InspectLibraryTop))
        || !program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::ReorderRegionTop))
    {
        return None;
    }

    let mut primary = program.clone();
    primary.operations.truncate(prefix_len);
    primary.operations.push(Operation::Return);
    Some((primary, count))
}
