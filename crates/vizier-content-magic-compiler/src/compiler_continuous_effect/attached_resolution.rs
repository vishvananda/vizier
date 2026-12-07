use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, Capability, DurationKind, Operation, Program, ProgramKind, Register,
    ScalarChoiceKind, ValueType,
};

use crate::{AbilitySpec, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword};

use super::{KEYWORD_CAPTURE, TARGET_CAPTURE};

pub(super) fn resolution(spec: &AbilitySpec) -> Option<Program> {
    if let [EffectSpec::ScalarValueChoice(choice)] = spec.effects.as_slice() {
        return crate::compiler_value_choice_attached::lower(choice);
    }
    let [
        EffectSpec::GrantKeyword {
            keyword,
            recipient: EffectRecipient::AttachedObject,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (spec.duration == Some(EffectDuration::UntilEndOfTurn)).then(|| keyword_resolution(*keyword))
}

pub(super) fn color_set_contribution(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::ScalarValueChoice(choice)] = spec.effects.as_slice() else {
        return None;
    };
    (choice.domain == ScalarChoiceKind::Color
        && choice.chooser == EffectRecipient::AbilityController
        && matches!(
            choice.use_value,
            crate::ability_spec::ChosenValueUse::RecordAndSetAttachedObjectColors
                | crate::ability_spec::ChosenValueUse::RecordAndSetTargetColors
        )
        && !choice.optional)
        .then(vizier_content_magic::chosen_colors::contribution)
}

fn keyword_resolution(keyword: GrantedKeyword) -> Program {
    let attached = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let keyword_value = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![attached, ability],
        captures: crate::compiler_continuous_captures::target_value_effect_captures(
            KEYWORD_CAPTURE,
        ),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateContinuousEffect,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: keyword_value,
                value: keyword.runtime_tag(),
            },
            Operation::Capture {
                capture_tag: TARGET_CAPTURE,
                value: attached,
            },
            Operation::Capture {
                capture_tag: KEYWORD_CAPTURE,
                value: keyword_value,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
