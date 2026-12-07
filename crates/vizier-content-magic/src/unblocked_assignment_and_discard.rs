//! Optional resolution using the unblocked event's attacker and defending player.
use vizier_rules::{
    ActionKind, Capability, CapturedRuleKind, DurationKind, Operation, Program, ProgramKind,
    Register, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let attacker = Register::new(0, ValueType::Object);
    let defender = Register::new(1, ValueType::Player);
    let target = Register::new(2, ValueType::Target);
    let rule = Register::new(3, ValueType::CapturedRule);
    let duration = Register::new(4, ValueType::Duration);
    let count = Register::new(5, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![attacker, defender],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CoreAction(ActionKind::CreateRuleEffect),
            Capability::CoreAction(ActionKind::DiscardRandom),
        ]
        .into(),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: attacker,
            },
            Operation::ConstCapturedRule {
                out: rule,
                value: CapturedRuleKind::AssignsNoCombatDamage,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                inputs: vec![rule, target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::DiscardRandom,
                inputs: vec![defender, count],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn is_program(candidate: &Program) -> bool {
    candidate
        .required_capabilities
        .contains(&Capability::CoreAction(ActionKind::DiscardRandom))
        && *candidate == program()
}
