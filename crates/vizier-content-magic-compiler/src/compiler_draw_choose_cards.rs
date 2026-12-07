use std::collections::BTreeSet;

use crate::ability_spec::{EffectRecipient, EffectSpec};
use crate::{AbilityAst, TriggerControllerScope, TriggerStep};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType,
};

pub(crate) fn settle_drawn_cards(
    draw_count: u16,
    choose_count: u16,
    life_cost: u32,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::step_trigger_ast(
            TriggerStep::Draw,
            TriggerControllerScope::SourceController,
            crate::SourceTapCondition::Any,
            EffectSpec::ThisTurnDrawnCardsLifeSettlement {
                draw_count,
                choose_count,
                life_cost,
                recipient: EffectRecipient::AbilityController,
            },
        ),
        "trigger.draw_step_draw_choose_cards_pay_life_or_top",
        "trigger.draw_step_draw_choose_cards_pay_life_or_top",
    )
}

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
