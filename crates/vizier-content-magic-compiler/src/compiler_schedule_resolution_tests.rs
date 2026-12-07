use super::resolution::{Immediate, Recipient, Registration, lower};
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CapturedRuleKind, Operation, QueryKind,
    ScheduleBoundaryKind, ValueType,
};

#[test]
fn schedule_registration_preserves_independent_bindings_effects_and_conditions() {
    let ruleset = crate::default_ruleset().unwrap();
    for boundary in (1..=8).map(|tag| ScheduleBoundaryKind::from_tag(tag).unwrap()) {
        for threshold in [None, Some(4)] {
            for (recipient, immediate) in [
                (
                    Recipient::Source,
                    Immediate::Continuous {
                        capture_target_power: false,
                        controller_capture: None,
                    },
                ),
                (
                    Recipient::Target,
                    Immediate::Continuous {
                        capture_target_power: false,
                        controller_capture: None,
                    },
                ),
                (
                    Recipient::Target,
                    Immediate::Continuous {
                        capture_target_power: true,
                        controller_capture: None,
                    },
                ),
                (
                    Recipient::Target,
                    Immediate::Rule(CapturedRuleKind::AttackIfAble),
                ),
                (
                    Recipient::Target,
                    Immediate::Rule(CapturedRuleKind::CantBlock),
                ),
            ] {
                let program = lower(
                    recipient,
                    immediate,
                    Registration::Boundary {
                        boundary,
                        activation_threshold: threshold,
                    },
                    vizier_rules::DurationKind::UntilEndOfTurn,
                )
                .expect("independent registration axes");
                ruleset.verify(&program).expect("typed registration");
                let expected_subject = match recipient {
                    Recipient::Source => (CaptureKind::SourceAtCreation, ValueType::Object),
                    Recipient::Target => (CaptureKind::LockedTarget, ValueType::Target),
                };
                let capture = &program.captures[0];
                assert_eq!(
                    (capture.tag, capture.kind, capture.value_type),
                    (0, expected_subject.0, expected_subject.1)
                );
                assert!(
                    program
                        .operations
                        .iter()
                        .any(|operation| matches!(operation,
                            Operation::ConstScheduleBoundary { value, .. } if *value == boundary
                        ))
                );
                let queries = program
                    .operations
                    .iter()
                    .filter_map(|operation| match operation {
                        Operation::Query {
                            kind: QueryKind::AbilityActivationsThisTurn,
                            inputs,
                            ..
                        } => Some(inputs),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(queries.len(), usize::from(threshold.is_some()));
                if let Some(inputs) = queries.first() {
                    assert_eq!(inputs[0].value_type, ValueType::Object);
                    assert!(program.parameters.contains(&inputs[0]));
                    assert_eq!(inputs[1], *program.parameters.last().unwrap());
                    assert!(matches!(&program.operations[program.operations.len() - 2],
                        Operation::If { then_operations, else_operations, .. }
                        if matches!(then_operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::ScheduleProgram, .. }])
                            && else_operations.is_empty()
                    ));
                } else {
                    assert!(matches!(
                        program.operations[program.operations.len() - 2],
                        Operation::ApplyAction {
                            kind: ActionKind::ScheduleProgram,
                            ..
                        }
                    ));
                }
                let mut missing_capability = program;
                missing_capability
                    .required_capabilities
                    .remove(&Capability::CoreAction(ActionKind::ScheduleProgram));
                assert!(ruleset.verify(&missing_capability).is_err());
            }
        }
    }
}

#[test]
fn delayed_registration_keeps_source_subject_and_value_captures_distinct() {
    let ruleset = crate::default_ruleset().unwrap();
    for immediate in [
        Immediate::Continuous {
            capture_target_power: false,
            controller_capture: None,
        },
        Immediate::Continuous {
            capture_target_power: true,
            controller_capture: None,
        },
        Immediate::Rule(CapturedRuleKind::AttackIfAble),
    ] {
        let program = lower(
            Recipient::Target,
            immediate,
            Registration::ZoneChange,
            vizier_rules::DurationKind::UntilEndOfTurn,
        )
        .unwrap();
        ruleset.verify(&program).expect("zone-change registration");
        let mut expected = vec![
            (0, CaptureKind::SourceAtCreation, ValueType::Object),
            (1, CaptureKind::LockedTarget, ValueType::Target),
        ];
        if matches!(
            immediate,
            Immediate::Continuous {
                capture_target_power: true,
                controller_capture: None,
            }
        ) {
            expected.extend([
                (2, CaptureKind::ChosenValue, ValueType::Int),
                (3, CaptureKind::ChosenValue, ValueType::Int),
            ]);
        }
        assert_eq!(
            program
                .captures
                .iter()
                .map(|capture| (capture.tag, capture.kind, capture.value_type))
                .collect::<Vec<_>>(),
            expected
        );
        assert!(matches!(&program.operations[program.operations.len() - 2],
            Operation::ApplyAction { kind: ActionKind::CreateDelayedTriggeredAbility, inputs, .. }
                if inputs[0] == program.parameters[2] && inputs[1] == program.parameters[0]
        ));
        assert!(
            lower(
                Recipient::Source,
                immediate,
                Registration::ZoneChange,
                vizier_rules::DurationKind::UntilEndOfTurn,
            )
            .is_none()
        );
    }
    assert!(
        lower(
            Recipient::Source,
            Immediate::Continuous {
                capture_target_power: true,
                controller_capture: None,
            },
            Registration::Boundary {
                boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
                activation_threshold: None,
            },
            vizier_rules::DurationKind::UntilEndOfTurn,
        )
        .is_none()
    );
}
