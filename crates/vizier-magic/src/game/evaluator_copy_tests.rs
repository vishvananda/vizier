use std::collections::BTreeSet;

use vizier_content_magic::ColorSet;
use vizier_core::ObjectId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::{EvaluationError, ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::TargetRef;

fn required(kind: ActionKind) -> BTreeSet<Capability> {
    BTreeSet::from([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(kind),
    ])
}

fn ruleset(kind: ActionKind) -> vizier_rules::Ruleset {
    let mut builder = RulesetBuilder::default();
    for capability in required(kind) {
        builder.provide_capability(capability);
    }
    builder.freeze().expect("copy action ruleset")
}

#[test]
fn copy_actions_preserve_explicit_runtime_policies() {
    super::copy_tokens::tests::copy_batch_preserves_last_known_source_and_refuses_out_of_bound_counts();
    let target = Register::new(0, ValueType::Target);
    let first_policy = Register::new(1, ValueType::Bool);
    let colors = Register::new(2, ValueType::Int);
    let second_policy = Register::new(3, ValueType::Bool);
    let spell = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, first_policy, colors, second_policy],
        captures: Vec::new(),
        required_capabilities: required(ActionKind::CopyTargetSpell),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CopyTargetSpell,
                inputs: vec![target, first_policy, colors, second_policy],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let target_value = TargetRef::Object(ObjectId::from_parts(17, 1));
    let blue_red = ColorSet::from_bits(0b1_0010).expect("blue-red color set");
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset(ActionKind::CopyTargetSpell),
            &spell,
            vec![
                RuntimeValue::Target(target_value.clone()),
                RuntimeValue::Bool(true),
                RuntimeValue::Int(i64::from(blue_red.bits())),
                RuntimeValue::Bool(false),
            ],
        ),
        Ok(vec![ProgramEffect::CopyTargetSpell {
            target: target_value.clone(),
            replace_colors: true,
            colors: blue_red,
            may_choose_new_targets: false,
            controller: None,
            exceptions: None,
        }])
    );

    let recopy = Program {
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, first_policy, second_policy],
        required_capabilities: required(ActionKind::MayBecomeCopyOfTarget),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MayBecomeCopyOfTarget,
                inputs: vec![target, first_policy, second_policy],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
        ..spell
    };
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset(ActionKind::MayBecomeCopyOfTarget),
            &recopy,
            vec![
                RuntimeValue::Target(target_value.clone()),
                RuntimeValue::Bool(false),
                RuntimeValue::Bool(true),
            ],
        ),
        Ok(vec![ProgramEffect::BecomeCopyOfTarget {
            target: target_value,
            copy_colors: false,
            retain_source_ability: true,
        }])
    );
}

#[test]
fn spell_copy_rejects_reserved_color_bits() {
    let target = Register::new(0, ValueType::Target);
    let replace_colors = Register::new(1, ValueType::Bool);
    let colors = Register::new(2, ValueType::Int);
    let choose_targets = Register::new(3, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, replace_colors, colors, choose_targets],
        captures: Vec::new(),
        required_capabilities: required(ActionKind::CopyTargetSpell),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CopyTargetSpell,
                inputs: vec![target, replace_colors, colors, choose_targets],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset(ActionKind::CopyTargetSpell),
            &program,
            vec![
                RuntimeValue::Target(TargetRef::Object(ObjectId::from_parts(18, 1))),
                RuntimeValue::Bool(true),
                RuntimeValue::Int(0b10_0000),
                RuntimeValue::Bool(true),
            ],
        ),
        Err(EvaluationError::InvalidColorMask(0b10_0000))
    );
}
