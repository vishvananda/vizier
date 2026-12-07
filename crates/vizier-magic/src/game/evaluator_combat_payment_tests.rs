use std::collections::BTreeSet;

use vizier_content_magic::AbilityDefId;
use vizier_core::ObjectId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, SelectorKind, ValueType,
};

use super::tests::NoQueries;
use super::{EvaluationError, ProgramEffect, RuntimeValue, evaluate};
use crate::state::{LastKnownId, ObjectReference, TargetRef};

fn first_strike_payment(
    objects: Vec<ObjectReference>,
    item_bound: u16,
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    let ability = Register::new(0, ValueType::Ability);
    let attackers = Register::new(1, ValueType::ObjectSet);
    let targets = Register::new(2, ValueType::TargetSet);
    let full_payment = Register::new(3, ValueType::Int);
    let partial_payment = Register::new(4, ValueType::Int);
    let grant_first_strike = Register::new(5, ValueType::Bool);
    let action = ActionKind::CombatTargetPaymentChoice;
    let required_capabilities = BTreeSet::from([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::StateQuery,
        Capability::CoreAction(action),
    ]);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, attackers],
        captures: vec![vizier_rules::CaptureSpec {
            tag: 0,
            kind: vizier_rules::CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }],
        required_capabilities: required_capabilities.clone(),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::TargetsFromObjects,
                inputs: vec![attackers],
                maximum: item_bound,
            },
            Operation::ConstInt {
                out: full_payment,
                value: 1,
            },
            Operation::ConstInt {
                out: partial_payment,
                value: 1,
            },
            Operation::ConstBool {
                out: grant_first_strike,
                value: true,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![
                    ability,
                    targets,
                    full_payment,
                    partial_payment,
                    grant_first_strike,
                ],
                continuation_slot: Some(0),
                item_bound,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in required_capabilities {
        builder.provide_capability(capability);
    }
    evaluate(
        &NoQueries,
        &builder.freeze().expect("combat payment ruleset"),
        &program,
        vec![
            RuntimeValue::Ability(AbilityDefId::from_index(2)),
            RuntimeValue::ObjectSet(objects),
        ],
    )
}

#[test]
fn first_strike_payment_retains_exact_attacker_incarnations_and_bounds() {
    let first = ObjectId::from_parts(7, 3);
    let replacement = ObjectId::from_parts(7, 4);
    assert_eq!(
        first_strike_payment(
            vec![
                ObjectReference::Live(first),
                ObjectReference::Live(replacement),
            ],
            2,
        ),
        Ok(vec![ProgramEffect::CombatTargetPayment {
            ability: AbilityDefId::from_index(2),
            full_payment: 1,
            partial_payment: 1,
            targets: vec![TargetRef::Object(first), TargetRef::Object(replacement)],
            unpaid_blockers_gain_first_strike: true,
            color: None,
        }])
    );
    assert_eq!(
        first_strike_payment(
            vec![
                ObjectReference::Live(first),
                ObjectReference::Live(replacement),
            ],
            1,
        ),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 2,
            maximum: 1,
        })
    );
    assert_eq!(
        first_strike_payment(
            vec![ObjectReference::LastKnown(LastKnownId::from_index(0))],
            1,
        ),
        Err(EvaluationError::MissingSelectorQuery(
            SelectorKind::TargetsFromObjects,
        ))
    );
}
