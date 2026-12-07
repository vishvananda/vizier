//! The standalone private inspection and chosen top-order program.

use vizier_rules::{
    ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, RegionKind, ValueType,
};

/// Decode the fixed window and whether its owner is an announced target.
/// The staged evaluator and renderer use the same exact standalone envelope.
#[must_use]
pub fn decode(program: &Program) -> Option<(u16, bool)> {
    let (owner, controller) = match program.parameters.as_slice() {
        [controller] => (controller, controller),
        [owner, controller] if owner != controller => (owner, controller),
        _ => return None,
    };
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) || !program.captures.is_empty()
        || owner.value_type != ValueType::Player
        || controller.value_type != ValueType::Player
    {
        return None;
    }
    let operations = if program.kind == ProgramKind::TriggerResolution && owner != controller {
        let [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            remaining @ ..,
        ] = program.operations.as_slice()
        else {
            return None;
        };
        if target != owner {
            return None;
        }
        remaining
    } else {
        program.operations.as_slice()
    };
    let [
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(region_owner),
        },
        Operation::ConstInt { out: count, value },
        Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop,
            inputs: inspect,
            continuation_slot: None,
            item_bound: inspected,
        },
        Operation::ApplyAction {
            kind: ActionKind::ReorderRegionTop,
            inputs: reorder,
            continuation_slot: Some(0),
            item_bound: reordered,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    let value = u16::try_from(*value).ok()?;
    (region_owner == owner
        && inspect.as_slice() == [*controller, *owner, *count]
        && reorder.as_slice() == [*controller, *library, *count]
        && (1..=MAXIMUM_BOUNDED_ITEMS).contains(&value)
        && value == *inspected
        && value == *reordered)
        .then_some((value, owner != controller))
}
