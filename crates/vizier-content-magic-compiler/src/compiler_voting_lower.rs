//! Voting returns captures consumed by ordinary zone, draw and layer programs.
use super::{RegionKind, VotingSelection};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, CaptureKind, CaptureSpec, ContributionKind, IR_VERSION,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, Register, SelectorKind,
    VOTE_OPTIONS_CAPTURE, ValueType,
};

pub(crate) fn select(
    selection: &VotingSelection,
    player: Register,
    mut next: impl FnMut(ValueType) -> Register,
    ops: &mut Vec<Operation>,
) -> Register {
    let region = next(ValueType::Region);
    let mut objects = next(ValueType::ObjectSet);
    ops.extend([
        Operation::ResolveRegion {
            out: region,
            kind: selection.region,
            owner: (selection.region == RegionKind::Graveyard).then_some(player),
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsInRegion,
            inputs: vec![region],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ]);
    for (types, selector) in [
        (&selection.types, SelectorKind::ObjectsInSetByCardType),
        (
            &selection.excluded,
            SelectorKind::ObjectsInSetWithoutCardType,
        ),
    ] {
        if types.is_empty() {
            continue;
        }
        let mask = next(ValueType::Int);
        let out = next(ValueType::ObjectSet);
        ops.extend([
            Operation::ConstInt {
                out: mask,
                value: types
                    .iter()
                    .fold(0, |mask, kind| mask | (1 << (*kind as u8))),
            },
            Operation::Select {
                out,
                selector,
                inputs: vec![objects, mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
        ]);
        objects = out;
    }
    if selection.not_controller {
        let out = next(ValueType::ObjectSet);
        ops.push(Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetNotControlledByPlayer,
            inputs: vec![objects, player],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        objects = out;
    }
    objects
}
pub(crate) fn protection_contribution() -> Program {
    let source = Register::new(0, ValueType::Object);
    let mask = Register::new(1, ValueType::Int);
    let operations = vec![
        Operation::LoadCapture {
            out: source,
            capture_tag: 0,
        },
        Operation::LoadCapture {
            out: mask,
            capture_tag: VOTE_OPTIONS_CAPTURE,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ProtectionFromCapturedColors,
            inputs: vec![source, mask],
        },
        Operation::Return,
    ];
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            CaptureSpec {
                tag: VOTE_OPTIONS_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::new(),
        operations,
    }
}
