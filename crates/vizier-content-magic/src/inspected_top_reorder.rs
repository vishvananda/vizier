//! The standalone private inspection and chosen top-order program.

use vizier_rules::{
    ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, RegionKind, Register,
    ValueType, choice_prefix::read_only,
};

/// Decode the window and whether its owner is an announced target. The size
/// is `None` when the program computes it (rule 608.2h). The staged evaluator
/// and renderer use the same exact standalone envelope.
#[must_use]
pub fn decode(program: &Program) -> Option<(Option<u16>, bool)> {
    let [
        leading @ ..,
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
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [controller, owner, count] = inspect.as_slice() else {
        return None;
    };
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) || !program.captures.is_empty()
        || !program.parameters.contains(controller)
        || !program.parameters.contains(owner)
        || owner.value_type != ValueType::Player
        || controller.value_type != ValueType::Player
    {
        return None;
    }
    let library = leading.iter().find_map(|operation| match operation {
        Operation::ResolveRegion {
            out,
            kind: RegionKind::Library,
            owner: Some(region_owner),
        } if region_owner == owner => Some(*out),
        _ => None,
    })?;
    if reorder.as_slice() != [*controller, library, *count] || inspected != reordered {
        return None;
    }
    let computed = leading.iter().any(
        |operation| matches!(operation, Operation::CheckedSubtract { out, .. } if out == count),
    );
    let size = if computed {
        (leading.iter().all(read_only) && *inspected == MAXIMUM_BOUNDED_ITEMS).then_some(None)?
    } else {
        let value = fixed_window(program, leading, *owner, *controller, *count)?;
        (value == *inspected).then_some(Some(value))?
    };
    Some((size, owner != controller))
}

/// The fixed form has no other reads or parameters.
fn fixed_window(
    program: &Program,
    leading: &[Operation],
    owner: Register,
    controller: Register,
    count: Register,
) -> Option<u16> {
    let parameters = if owner == controller {
        program.parameters.as_slice() == [controller]
    } else {
        program.parameters.as_slice() == [owner, controller]
    };
    if !parameters {
        return None;
    }
    let leading = if program.kind == ProgramKind::TriggerResolution && owner != controller {
        let [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            remaining @ ..,
        ] = leading
        else {
            return None;
        };
        if *target != owner {
            return None;
        }
        remaining
    } else {
        leading
    };
    let [
        Operation::ResolveRegion { .. },
        Operation::ConstInt { out, value },
    ] = leading
    else {
        return None;
    };
    let value = u16::try_from(*value).ok()?;
    (*out == count && (1..=MAXIMUM_BOUNDED_ITEMS).contains(&value)).then_some(value)
}
