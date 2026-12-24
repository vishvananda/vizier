//! CR 702.101: one independently payable trigger for each printed extort.
use crate::{AbilityKind, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, Register,
    SelectorKind, ValueType,
};

pub(crate) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Primitive(EffectPrimitive::DrainOpponentLife {
        amount: NumberExpr::Constant(amount),
        beneficiary: EffectRecipient::AbilityController,
    }) = effect
    else {
        return None;
    };
    if *amount < 0 {
        return None;
    }
    Some(drain_opponents(*amount, kind))
}

pub(crate) fn drain_opponents(amount: i64, kind: AbilityKind) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let players = Register::new(1, ValueType::PlayerSet);
    let loss = Register::new(2, ValueType::Int);
    let action = ActionKind::DrainOpponentLife;
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
            Capability::CoreAction(action),
        ]
        .into_iter()
        .collect(),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: loss,
                value: amount,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![players, controller, loss],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "compiler_extort_tests.rs"]
pub(crate) mod tests;
