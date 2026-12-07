use super::*;

#[test]
fn last_known_source_skips_target_mutation_but_preserves_other_effects() {
    let source = Register::new(0, ValueType::Object);
    let objects = Register::new(1, ValueType::ObjectSet);
    let target = Register::new(2, ValueType::Target);
    let duration = Register::new(3, ValueType::Duration);
    let source_set = Register::new(4, ValueType::ObjectSet);
    let removal = Register::new(5, ValueType::CombatMembership);
    let unblocking = Register::new(6, ValueType::CombatMembership);
    let rule = Register::new(7, ValueType::CapturedRule);
    let actions = [
        ActionKind::ChangeCombatMembership,
        ActionKind::CreateRuleEffect,
        ActionKind::ChangeCombatMembership,
    ];
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, objects],
        captures: Vec::new(),
        required_capabilities: actions.map(Capability::CoreAction).into(),
        operations: vec![
            Operation::AsObjectSet {
                out: source_set,
                input: source,
            },
            Operation::ConstCombatMembership {
                out: removal,
                value: vizier_rules::CombatMembershipKind::Remove,
            },
            Operation::ConstCombatMembership {
                out: unblocking,
                value: vizier_rules::CombatMembershipKind::BecomeUnblocked,
            },
            Operation::ConstCapturedRule {
                out: rule,
                value: vizier_rules::CapturedRuleKind::CantBlock,
            },
            Operation::AsTarget {
                out: target,
                input: source,
            },
            Operation::ApplyAction {
                kind: actions[0],
                inputs: vec![removal, source_set],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: actions[1],
                inputs: vec![rule, target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: actions[2],
                inputs: vec![unblocking, objects],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for action in actions {
        builder.provide_capability(Capability::CoreAction(action));
    }
    let ruleset = builder.freeze().unwrap();
    let live = ObjectReference::Live(ObjectId::from_parts(7, 1));
    let lki = ObjectReference::LastKnown(crate::state::LastKnownId::from_index(1));
    for object in [live.clone(), lki.clone()] {
        let mut expected = vec![ProgramEffect::ChangeCombatMembership {
            kind: crate::game::combat_effect::MembershipChange::Remove,
            objects: vec![object.clone()],
        }];
        if object == live {
            expected.push(ProgramEffect::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::CantBlock,
                subject: crate::game::rule_query_effect::Subject::Object(object.clone()),
                duration: DurationKind::UntilEndOfTurn,
            });
        }
        expected.push(ProgramEffect::ChangeCombatMembership {
            kind: crate::game::combat_effect::MembershipChange::BecomeUnblocked,
            objects: vec![live.clone()],
        });
        assert_eq!(
            evaluate(
                &NoQueries,
                &ruleset,
                &program,
                vec![
                    RuntimeValue::Object(object),
                    RuntimeValue::ObjectSet(vec![live.clone()])
                ]
            ),
            Ok(expected)
        );
    }
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Object(lki),
                RuntimeValue::ObjectSet(vec![live.clone(), live])
            ]
        ),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 2,
            maximum: 1
        })
    );
}
