//! Apply the ordinary regeneration restriction to creatures in a damage receipt.

use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CapturedRuleKind, DurationKind, IR_VERSION,
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind,
    Register, SelectorKind, ValueType,
};

#[must_use]
pub fn program(amount: i64) -> Program {
    let target = Register::new(0, ValueType::Target);
    let damage = Register::new(1, ValueType::Int);
    let receipt = Register::new(2, ValueType::DamageResult);
    let damaged = Register::new(3, ValueType::ObjectSet);
    let type_mask = Register::new(4, ValueType::Int);
    let creatures = Register::new(5, ValueType::ObjectSet);
    let rule = Register::new(6, ValueType::CapturedRule);
    let duration = Register::new(7, ValueType::Duration);
    let creature = Register::new(8, ValueType::Object);
    let subject = Register::new(9, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::DamageProposal,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateRuleEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: damage,
                value: amount,
            },
            Operation::ProposeEventWithResult {
                out: receipt,
                kind: ProposalKind::Damage,
                inputs: vec![target, damage],
            },
            Operation::Select {
                out: damaged,
                selector: SelectorKind::ObjectsDealtDamage,
                inputs: vec![receipt],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: type_mask,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: creatures,
                selector: SelectorKind::ObjectsInSetByCardType,
                inputs: vec![damaged, type_mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstCapturedRule {
                out: rule,
                value: CapturedRuleKind::CantRegenerate,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ForEach {
                collection: creatures,
                item: creature,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: subject,
                        input: creature,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateRuleEffect,
                        inputs: vec![rule, subject, duration],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn decode(value: &Program) -> Option<(Register, Register)> {
    let [target] = value.parameters.as_slice() else {
        return None;
    };
    let Operation::ConstInt {
        out: amount,
        value: damage,
    } = value.operations.get(1)?
    else {
        return None;
    };
    (value == &program(*damage)).then_some((*target, *amount))
}
