use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DurationKind, IR_VERSION, Operation, Program,
    ProgramKind, Register, RulesetBuilder, ValueType,
};

use super::tests::NoQueries;
use super::{ProgramEffect, RuntimeValue, evaluate};
use crate::state::TargetRef;

#[test]
fn attack_requirement_action_preserves_target_and_duration() {
    crate::game::attack_requirement::tests::directed_attack_requires_its_defender_only_when_able();
    let target = Register::new(0, ValueType::Target);
    let duration = Register::new(1, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateRuleEffect,
        )]),
        operations: vec![
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ConstCapturedRule {
                out: Register::new(2, ValueType::CapturedRule),
                value: vizier_rules::CapturedRuleKind::AttackIfAble,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                inputs: vec![Register::new(2, ValueType::CapturedRule), target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::CoreAction(ActionKind::CreateRuleEffect));
    let ruleset = ruleset.freeze().expect("ruleset");
    let target = TargetRef::Player(PlayerId(4));

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Target(target.clone())],
        ),
        Ok(vec![ProgramEffect::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::AttackIfAble,
            subject: crate::game::rule_query_effect::Subject::Player(PlayerId(4)),
            duration: DurationKind::UntilEndOfTurn,
        }])
    );
    let object = vizier_core::ObjectId::from_parts(7, 1);
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Target(TargetRef::Object(object))]
        ),
        Ok(vec![ProgramEffect::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::AttackIfAble,
            subject: crate::game::rule_query_effect::Subject::Object(
                crate::state::ObjectReference::Live(object)
            ),
            duration: DurationKind::UntilEndOfTurn,
        }])
    );
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Target(TargetRef::Team(crate::state::TeamId(
                1
            )))]
        ),
        Err(super::EvaluationError::UnsupportedAction(
            ActionKind::CreateRuleEffect
        ))
    );
    let mut restriction = program;
    restriction.operations[1] = Operation::ConstCapturedRule {
        out: Register::new(2, ValueType::CapturedRule),
        value: vizier_rules::CapturedRuleKind::CantBlock,
    };
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &restriction,
            vec![RuntimeValue::Target(TargetRef::Object(object))]
        ),
        Ok(vec![ProgramEffect::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::CantBlock,
            subject: crate::game::rule_query_effect::Subject::Object(
                crate::state::ObjectReference::Live(object)
            ),
            duration: DurationKind::UntilEndOfTurn,
        }])
    );
    for invalid in [
        TargetRef::Player(PlayerId(4)),
        TargetRef::Team(crate::state::TeamId(1)),
    ] {
        assert_eq!(
            evaluate(
                &NoQueries,
                &ruleset,
                &restriction,
                vec![RuntimeValue::Target(invalid)]
            ),
            Err(super::EvaluationError::UnsupportedAction(
                ActionKind::CreateRuleEffect
            ))
        );
    }
}
