use std::collections::BTreeSet;

use crate::ability_spec::{EffectRecipient, EffectSpec};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType,
};

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::ThisTurnDrawnCardsLifeSettlement {
        draw_count,
        choose_count,
        life_cost,
        recipient: EffectRecipient::AbilityController,
    } = effect
    else {
        return None;
    };
    let player = Register::new(0, ValueType::Player);
    let draw = Register::new(1, ValueType::Int);
    let choose = Register::new(2, ValueType::Int);
    let life = Register::new(3, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DrawProposal,
            Capability::LifeChangeProposal,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ThisTurnDrawnCardsLifeSettlement),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: draw,
                value: i64::from(*draw_count),
            },
            Operation::ConstInt {
                out: choose,
                value: i64::from(*choose_count),
            },
            Operation::ConstInt {
                out: life,
                value: i64::from(*life_cost),
            },
            Operation::ApplyAction {
                kind: ActionKind::ThisTurnDrawnCardsLifeSettlement,
                inputs: vec![player, draw, choose, life],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}
