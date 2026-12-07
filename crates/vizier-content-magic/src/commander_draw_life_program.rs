//! Bind a nontargeted commander choice before the shared ordered proposals.
use crate::draw_life_program::{self, Count};
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IterationAuthority, Operation, Program,
    ProgramKind, QueryKind, Register, SELECTED_OBJECTS_CAPTURE, ValueType,
};

pub(super) fn program(kind: ProgramKind) -> Program {
    let mut program = draw_life_program::program(Count::ChosenX, kind);
    let player = program.parameters[0];
    let amount = program.parameters.pop().expect("bound amount parameter");
    let options = Register::new(4, ValueType::ObjectSet);
    let count = Register::new(5, ValueType::Int);
    let selected = Register::new(6, ValueType::ObjectSet);
    let chosen = Register::new(7, ValueType::Object);
    let mut effects = vec![Operation::Query {
        out: amount,
        kind: QueryKind::ObjectManaValue,
        inputs: vec![chosen],
    }];
    program.operations.pop();
    effects.append(&mut program.operations);
    program.operations = vec![
        Operation::Query {
            out: options,
            kind: QueryKind::OwnedCommandersOnBattlefieldOrCommand,
            inputs: vec![player],
        },
        Operation::ConstInt {
            out: count,
            value: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            inputs: vec![player, options, count],
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::LoadCapture {
            out: selected,
            capture_tag: SELECTED_OBJECTS_CAPTURE,
        },
        Operation::ForEach {
            collection: selected,
            item: chosen,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: effects,
        },
        Operation::Return,
    ];
    program.captures.push(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    program.required_capabilities.extend([
        Capability::StateQuery,
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::ObjectSelection),
    ]);
    program
}
