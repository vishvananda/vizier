use std::collections::BTreeSet;

use vizier_content_magic::{BasicLandType, CounterKind};
use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::tests::NoQueries;
use super::{ProgramEffect, RuntimeValue, evaluate};
use crate::state::TargetRef;

#[test]
fn marked_land_actions_preserve_target_counter_and_basic_land_type() {
    super::megamorph_tests::face_up_actions_preserve_counter_distinction();
    let target_register = Register::new(0, ValueType::Target);
    let counter_register = Register::new(1, ValueType::Int);
    let land_type_register = Register::new(2, ValueType::Int);
    let mark = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target_register, counter_register, land_type_register],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::MarkLandWithCounteredBasicLandType,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MarkLandWithCounteredBasicLandType,
                inputs: vec![target_register, counter_register, land_type_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::CoreAction(
        ActionKind::MarkLandWithCounteredBasicLandType,
    ));
    ruleset.provide_capability(Capability::CoreAction(
        ActionKind::CreateMarkedLandCounterCleanup,
    ));
    let ruleset = ruleset.freeze().expect("marked-land ruleset");
    let target = TargetRef::Player(PlayerId(2));

    for &counter_kind in CounterKind::ALL {
        for land_type in BasicLandType::ALL {
            assert_eq!(
                evaluate(
                    &NoQueries,
                    &ruleset,
                    &mark,
                    vec![
                        RuntimeValue::Target(target.clone()),
                        RuntimeValue::Int(counter_kind.runtime_tag()),
                        RuntimeValue::Int(i64::from(land_type.runtime_bit())),
                    ]
                ),
                Ok(vec![ProgramEffect::MarkLandWithCounterType {
                    target: target.clone(),
                    counter_kind,
                    land_type,
                }])
            );
        }
    }
    for (counter, land) in [
        (-1, 4),
        (0, 4),
        (256, 4),
        (i64::MAX, 4),
        (35, 0),
        (35, 3),
        (35, 32),
        (35, -1),
    ] {
        assert!(
            evaluate(
                &NoQueries,
                &ruleset,
                &mark,
                vec![
                    RuntimeValue::Target(target.clone()),
                    RuntimeValue::Int(counter),
                    RuntimeValue::Int(land),
                ]
            )
            .is_err(),
            "{counter}/{land}"
        );
    }

    let cleanup_counter = Register::new(0, ValueType::Int);
    let cleanup = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![cleanup_counter],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateMarkedLandCounterCleanup,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CreateMarkedLandCounterCleanup,
                inputs: vec![cleanup_counter],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    for &counter_kind in CounterKind::ALL {
        assert_eq!(
            evaluate(
                &NoQueries,
                &ruleset,
                &cleanup,
                vec![RuntimeValue::Int(counter_kind.runtime_tag())]
            ),
            Ok(vec![ProgramEffect::ArmCounterCleanup { counter_kind }])
        );
    }
    for tag in [-1, 0, 256, i64::MAX] {
        assert!(evaluate(&NoQueries, &ruleset, &cleanup, vec![RuntimeValue::Int(tag)]).is_err());
    }
}
