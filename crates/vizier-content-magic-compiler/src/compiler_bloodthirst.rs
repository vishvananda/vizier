//! Bloodthirst is an entry replacement, never an enters-the-battlefield trigger.
use crate::{AbilityAst, EffectSpec};
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, Operation, Program, ProgramKind, QueryKind,
    Register, ValueType,
};

pub(super) fn bloodthirst(amount: Option<u32>) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::Bloodthirst(amount)),
        "keyword.bloodthirst",
        "bloodthirst.entry_counters",
    )
}

pub(super) fn program(amount: Option<u32>) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let damage = Register::new(2, ValueType::Int);
    let counter = Register::new(3, ValueType::Int);
    let count = Register::new(4, ValueType::Int);
    let zero = Register::new(5, ValueType::Int);
    let applies = Register::new(6, ValueType::Bool);
    let mut operations = vec![
        Operation::Query {
            out: controller,
            kind: QueryKind::TargetController,
            inputs: vec![incoming],
        },
        Operation::Query {
            out: damage,
            kind: QueryKind::OpponentsDamageThisTurn,
            inputs: vec![controller],
        },
        Operation::ConstInt {
            out: counter,
            value: crate::CounterKind::PlusOnePlusOne.runtime_tag(),
        },
    ];
    if let Some(amount) = amount {
        operations.push(Operation::ConstInt {
            out: count,
            value: i64::from(amount),
        });
    }
    operations.extend([
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: applies,
            left: damage,
            right: zero,
            comparison: IntegerComparison::GreaterThan,
        },
        Operation::If {
            condition: applies,
            then_operations: vec![Operation::ApplyAction {
                kind: ActionKind::PutEntryCounters,
                inputs: vec![
                    incoming,
                    counter,
                    if amount.is_some() { count } else { damage },
                ],
                continuation_slot: None,
                item_bound: 1,
            }],
            else_operations: Vec::new(),
        },
        Operation::Return,
    ]);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::PutEntryCounters),
        ]
        .into(),
        operations,
    }
}

pub(super) fn validate_source_keyword(
    card: &crate::source::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|k| k.eq_ignore_ascii_case("Bloodthirst"))
        && !abilities
            .iter()
            .any(|a| a.mechanic_id == "bloodthirst.entry_counters")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 10,
            detail: "Bloodthirst requires its printed numeric value or X".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_bloodthirst_tests.rs"]
pub(crate) mod tests;
