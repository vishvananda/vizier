//! An ordered choice over the live remainder of a library observation.

use vizier_rules::{
    ActionKind, CaptureKind, LibrarySelectionPolicy, Operation, Program, Register, SelectorKind,
    ValueType,
};

use crate::bound_library_inspection::{self, InspectedSelection};
use crate::bound_library_move::{self, Destination};
use crate::bound_library_search::SelectionBinding;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderedDestination {
    Library { bottom: bool },
    Graveyard,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemainderOrder {
    pub chooser: Register,
    pub remaining: Register,
    pub maximum: u16,
    pub selection: InspectedSelection,
    pub first: Destination,
    pub reveal: bool,
    /// First instruction after computing library membership.
    pub start: usize,
    /// First instruction after the order answer has been made.
    pub resume: usize,
    pub destination: OrderedDestination,
}

/// A private, fixed observation with one selection for hand and a second
/// for the order. Every inspected card is a candidate, so the first offer
/// also describes the entire window to an independent recipient root.
#[must_use]
pub fn private_hand_window(program: &Program) -> Option<InspectedSelection> {
    let order = decode(program)?;
    let selection = order.selection;
    (order.first == Destination::OwnersHand
        && order.destination == OrderedDestination::Graveyard
        && !order.reveal
        && selection.computed.is_none()
        && selection.maximum == 1
        && selection.filter.0.is_empty())
    .then_some(selection)
}

/// Order every member of a bounded library set.
#[must_use]
pub fn order(
    chooser: Register,
    objects: Register,
    ordered: Register,
    maximum: u16,
    first: u16,
) -> Option<Vec<Operation>> {
    let count = Register::new(first, ValueType::Int);
    let mut operations = vec![Operation::ConstInt {
        out: count,
        value: i64::from(maximum),
    }];
    SelectionBinding {
        chooser,
        owner: chooser,
        result: ordered,
        maximum,
        policy: LibrarySelectionPolicy {
            require_count: true,
            ordered: true,
        },
        slot: 1,
    }
    .emit(objects, count, first.checked_add(1)?, &mut operations)?;
    Some(operations)
}

/// The checked program window and its sole live object-set input at the order.
/// The final consumer reads only the order answer and the controller parameter.
#[must_use]
pub fn decode(program: &Program) -> Option<RemainderOrder> {
    // The viewer of the observation orders its remainder.
    let chooser = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop,
                inputs,
                ..
            } => inputs.first(),
            _ => None,
        })?;
    if !program.parameters.contains(chooser) || chooser.value_type != ValueType::Player {
        return None;
    }
    let (controller_capture, body) = match program.operations.as_slice() {
        [Operation::Capture { value, capture_tag }, body @ ..]
            if value == chooser
                && program.captures.iter().any(|capture| {
                    capture.tag == *capture_tag && capture.kind == CaptureKind::ControllerAtCreation
                }) =>
        {
            (1, body)
        }
        body => (0, body),
    };
    let inspection = bound_library_inspection::decode_prefix(body, *chooser, *chooser)?;
    let (reveal, effects) =
        bound_library_inspection::reveal(inspection.effects, inspection.selected);
    let [
        first_move,
        Operation::Select {
            out: remaining,
            selector: SelectorKind::ObjectsInSetInRegion,
            inputs,
            maximum: bound,
        },
        suffix @ ..,
    ] = effects
    else {
        return None;
    };
    let selection = inspection.selection;
    // Only a computed window can read other parameters, such as X.
    if selection.computed.is_none() && program.parameters.len() != 1 {
        return None;
    }
    if inputs.as_slice() != [inspection.domain.objects, inspection.domain.region]
        || *bound != selection.inspected_count
    {
        return None;
    }
    let first =
        bound_library_move::decode(first_move, *chooser, inspection.selected, selection.maximum)?;
    let first_is_supported = match first {
        Destination::OwnersHand
        | Destination::OwnersGraveyard
        | Destination::Battlefield { .. } => true,
        Destination::Exile => false,
    };
    if !first_is_supported
        || (selection.battlefield_eligibility && !matches!(first, Destination::Battlefield { .. }))
    {
        return None;
    }
    decode_order(
        suffix,
        *chooser,
        *remaining,
        selection,
        controller_capture + body.len() - suffix.len(),
        first,
        reveal,
    )
}

fn decode_order(
    suffix: &[Operation],
    chooser: Register,
    remaining: Register,
    selection: InspectedSelection,
    start: usize,
    first: Destination,
    reveal: bool,
) -> Option<RemainderOrder> {
    let [
        Operation::ConstInt { out: count, .. },
        _,
        _,
        _,
        Operation::LoadCapture { out: ordered, .. },
        effects @ ..,
        Operation::Return,
    ] = suffix
    else {
        return None;
    };
    let maximum = selection.inspected_count;
    let prefix = order(chooser, remaining, *ordered, maximum, count.index)?;
    if !suffix.starts_with(&prefix) {
        return None;
    }
    let destination = match effects {
        [
            Operation::ConstBool { out, value: bottom },
            Operation::ApplyAction {
                kind: ActionKind::ReorderLibraryObjects,
                inputs,
                continuation_slot: None,
                item_bound,
            },
        ] if inputs.as_slice() == [chooser, *ordered, *out] && *item_bound == maximum => {
            OrderedDestination::Library { bottom: *bottom }
        }
        [movement]
            if bound_library_move::decode(movement, chooser, *ordered, maximum)
                == Some(Destination::OwnersGraveyard) =>
        {
            OrderedDestination::Graveyard
        }
        _ => return None,
    };
    Some(RemainderOrder {
        chooser,
        remaining,
        maximum,
        selection,
        first,
        reveal,
        start,
        resume: start + prefix.len() - 1,
        destination,
    })
}
