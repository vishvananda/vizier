//! Shared selection and sacrifice of the objects chosen by a resolving program.

use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, Operation,
    PERFORMED_SACRIFICES_CAPTURE, Program, Register, SELECTED_OBJECTS_CAPTURE, ValueType,
};

pub const CAPTURES: [CaptureSpec; 2] = [
    CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    },
    CaptureSpec {
        tag: PERFORMED_SACRIFICES_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    },
];

#[must_use]
pub fn observes_batch(program: &Program) -> bool {
    program.captures.contains(&CAPTURES[1])
}

/// The selected set pays a sacrifice only on the nonempty branch. Unlike
/// a counted batch this form does not need a performed-sacrifices receipt.
#[must_use]
pub fn pays_with_selection(program: &Program) -> bool {
    use vizier_rules::{IntegerComparison, QueryKind};

    program.operations.windows(6).any(|steps| {
        let [
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                ..
            },
            Operation::LoadCapture {
                out: chosen,
                capture_tag: SELECTED_OBJECTS_CAPTURE,
            },
            Operation::Query {
                out: size,
                kind: QueryKind::ObjectSetSize,
                inputs,
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: empty,
                left,
                right,
                comparison: IntegerComparison::Equal,
            },
            Operation::If {
                condition,
                else_operations,
                ..
            },
        ] = steps
        else {
            return false;
        };
        inputs.as_slice() == [*chosen]
            && left == size
            && right == zero
            && condition == empty
            && matches!(else_operations.as_slice(),
                [Operation::ApplyAction { kind: ActionKind::BatchSacrifice, inputs: paid, .. }]
                if paid.as_slice() == [*chosen])
    })
}

#[must_use]
pub fn operations(
    player: Register,
    candidates: Register,
    count: Register,
    selected: Register,
) -> [Operation; 3] {
    [
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            inputs: vec![player, candidates, count],
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::LoadCapture {
            out: selected,
            capture_tag: SELECTED_OBJECTS_CAPTURE,
        },
        Operation::ApplyAction {
            kind: ActionKind::BatchSacrifice,
            inputs: vec![selected],
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
    ]
}

#[must_use]
pub fn operands(operations: &[Operation]) -> Option<[Register; 3]> {
    let [
        Operation::ApplyAction { inputs, .. },
        Operation::LoadCapture { out, .. },
        _,
    ] = operations
    else {
        return None;
    };
    let [player, candidates, count] = inputs.as_slice() else {
        return None;
    };
    (operations == self::operations(*player, *candidates, *count, *out)).then_some([
        *player,
        *candidates,
        *count,
    ])
}
