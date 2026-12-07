//! Turn-lived mana production from trigger-captured damage.
use crate::{EffectSpec, ManaAmount, ManaColor, TriggerEffect};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, DecisionKind, Operation, Program, ProgramKind, Register, SelectorKind,
    ValueType,
};

pub(crate) fn lower_choosing_color(amount_value: u32) -> Program {
    let player = Register::new(0, ValueType::Player);
    let options = Register::new(1, ValueType::DecisionOptionSet);
    let color = Register::new(2, ValueType::Color);
    let amount = Register::new(3, ValueType::Int);
    let expiry = Register::new(4, ValueType::Int);
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ProduceColoredMana),
        ]),
        operations: vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::ColorOptions,
                inputs: Vec::new(),
                maximum: 5,
            },
            Operation::Choose {
                out: color,
                player,
                options,
                kind: DecisionKind::Color,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ConstInt {
                out: amount,
                value: i64::from(amount_value),
            },
            Operation::ConstInt {
                out: expiry,
                value: i64::from(vizier_rules::ResourceLifetime::Turn.tag()),
            },
            Operation::ApplyAction {
                kind: ActionKind::ProduceColoredMana,
                inputs: vec![player, color, amount, expiry],
                continuation_slot: None,
                item_bound: u16::try_from(amount_value).unwrap_or(u16::MAX),
            },
            Operation::Return,
        ],
    };
    crate::compiler_trigger_controller_binding::bind(&mut program, player);
    program
}

pub(crate) fn lower(color: ManaColor, amount: ManaAmount) -> Option<Program> {
    if amount != ManaAmount::CapturedDamage {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    let resource = Register::new(2, ValueType::Int);
    let expiry = Register::new(3, ValueType::Int);
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::AddResource)]),
        operations: vec![
            Operation::ConstInt {
                out: resource,
                value: color as i64,
            },
            Operation::ConstInt {
                out: expiry,
                value: i64::from(vizier_rules::ResourceLifetime::Turn.tag()),
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![player, resource, amount, expiry],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    crate::compiler_trigger_controller_binding::bind(&mut program, player);
    Some(program)
}

pub(crate) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::TriggerPlayerChange {
        effect: TriggerEffect::AddManaUntilEndOfTurn { color, amount },
    } = effect
    else {
        return None;
    };
    lower(*color, *amount)
}
