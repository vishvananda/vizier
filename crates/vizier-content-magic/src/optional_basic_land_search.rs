//! Optional search, tapped delivery and shuffle share one exact typed contract.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, DecisionKind, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind,
    Register, SelectorKind, ValueType,
};

#[must_use]
pub fn program(tapped: bool, kind: ProgramKind) -> Program {
    let player = Register::new(0, ValueType::Player);
    let options = Register::new(1, ValueType::DecisionOptionSet);
    let accepted = Register::new(2, ValueType::Bool);
    let tapped_register = Register::new(3, ValueType::Bool);
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::SearchBasicLandToBattlefield),
            Capability::CoreAction(ActionKind::ShuffleLibrary),
        ]),
        operations: vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::Choose {
                out: accepted,
                player,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ConstBool {
                out: tapped_register,
                value: tapped,
            },
            Operation::If {
                condition: accepted,
                then_operations: vec![
                    Operation::ApplyAction {
                        kind: ActionKind::SearchBasicLandToBattlefield,
                        inputs: vec![player, tapped_register],
                        continuation_slot: Some(1),
                        item_bound: MAXIMUM_BOUNDED_ITEMS,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::ShuffleLibrary,
                        inputs: vec![player],
                        continuation_slot: None,
                        item_bound: MAXIMUM_BOUNDED_ITEMS,
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    };
    if kind == ProgramKind::TriggerResolution {
        crate::attached_player_trigger_programs::bind_controller(&mut program, player);
    }
    program
}

/// An active search in this exact program proves its one optional answer was
/// yes. Its prefix has no mutations or hidden queries to replay or guess.
#[must_use]
pub fn tapped(value: &Program) -> Option<bool> {
    if !matches!(
        value.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) {
        return None;
    }
    [false, true]
        .into_iter()
        .find(|tapped| *value == program(*tapped, value.kind))
}
