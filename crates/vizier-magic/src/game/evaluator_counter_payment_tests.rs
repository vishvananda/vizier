use std::collections::BTreeSet;

use vizier_content_magic::AbilityDefId;
use vizier_core::ObjectId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::{EvaluationError, ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::TargetRef;

fn ruleset() -> vizier_rules::Ruleset {
    let mut builder = RulesetBuilder::default();
    for capability in [
        Capability::CostCalculation,
        Capability::CostPayment,
        Capability::PlayerDecision,
        Capability::CandidateSelection,
        Capability::CoreAction(ActionKind::CounterTargetUnlessControllerPays),
        Capability::CoreAction(ActionKind::CombatTargetPaymentChoice),
        Capability::StateQuery,
    ] {
        builder.provide_capability(capability);
    }
    builder.freeze().expect("counter-payment ruleset")
}

fn program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let tap_mana_lands = Register::new(2, ValueType::Bool);
    let empty_mana_pool = Register::new(3, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, amount, tap_mana_lands, empty_mana_pool],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CostCalculation,
            Capability::CostPayment,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CounterTargetUnlessControllerPays),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CounterTargetUnlessControllerPays,
                inputs: vec![target, amount, tap_mana_lands, empty_mana_pool],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[test]
fn counter_payment_action_preserves_explicit_unpaid_policies() {
    super::spell_mastery_tests::counter_payment_prefix_defers_the_guard_until_after_its_outcome();
    super::action::backup::tests::self_other_and_zero_keep_independent_counter_and_grant_semantics(
    );
    let target = TargetRef::Object(ObjectId::from_parts(17, 1));
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset(),
            &program(),
            vec![
                RuntimeValue::Target(target.clone()),
                RuntimeValue::Int(3),
                RuntimeValue::Bool(false),
                RuntimeValue::Bool(true),
            ],
        ),
        Ok(vec![ProgramEffect::CounterTargetUnlessControllerPays {
            target,
            amount: 3,
            tap_mana_lands_if_unpaid: false,
            empty_mana_pool_if_unpaid: true,
        }])
    );

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset(),
            &program(),
            vec![
                RuntimeValue::Target(TargetRef::Object(ObjectId::from_parts(18, 1))),
                RuntimeValue::Int(-2),
                RuntimeValue::Bool(false),
                RuntimeValue::Bool(false),
            ],
        ),
        Err(EvaluationError::InvalidManaAmount(-2))
    );

    let target = TargetRef::Object(ObjectId::from_parts(19, 1));
    let ability = Register::new(0, ValueType::Ability);
    let target_set = Register::new(1, ValueType::TargetSet);
    let full_payment = Register::new(2, ValueType::Int);
    let partial_payment = Register::new(3, ValueType::Int);
    let grant_first_strike = Register::new(4, ValueType::Bool);
    let combat_program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, target_set],
        captures: vec![vizier_rules::CaptureSpec {
            tag: 0,
            kind: vizier_rules::CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CombatTargetPaymentChoice),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: full_payment,
                value: 2,
            },
            Operation::ConstInt {
                out: partial_payment,
                value: 1,
            },
            Operation::ConstBool {
                out: grant_first_strike,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::CombatTargetPaymentChoice,
                inputs: vec![
                    ability,
                    target_set,
                    full_payment,
                    partial_payment,
                    grant_first_strike,
                ],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset(),
            &combat_program,
            vec![
                RuntimeValue::Ability(AbilityDefId::from_index(1)),
                RuntimeValue::TargetSet(vec![target.clone()]),
            ],
        ),
        Ok(vec![ProgramEffect::CombatTargetPayment {
            ability: AbilityDefId::from_index(1),
            targets: vec![target],
            full_payment: 2,
            partial_payment: 1,
            unpaid_blockers_gain_first_strike: false,
            color: None,
        }])
    );
}
