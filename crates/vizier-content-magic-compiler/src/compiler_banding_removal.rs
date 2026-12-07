use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, ContributionKind, DurationKind, IR_VERSION,
    Operation, Program, ProgramKind, Register, ValueType,
};

use crate::{AbilitySpec, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword};

fn keywords(spec: &AbilitySpec) -> Option<Vec<GrantedKeyword>> {
    if spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || !(2..=8).contains(&spec.effects.len())
    {
        return None;
    }
    let keywords = spec
        .effects
        .iter()
        .map(|effect| match effect {
            EffectSpec::RemoveKeyword {
                keyword,
                recipient: EffectRecipient::Target,
            } => Some(*keyword),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    if keywords
        .iter()
        .enumerate()
        .any(|(index, keyword)| keywords[..index].contains(keyword))
    {
        return None;
    }
    Some(keywords)
}

pub(crate) fn resolution(spec: &AbilitySpec) -> Option<Program> {
    let keywords = keywords(spec)?;
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let duration = Register::new(u16::try_from(keywords.len() + 2).ok()?, ValueType::Duration);
    let mut captures = crate::compiler_continuous_captures::target_effect_captures();
    let mut operations = vec![
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::Capture {
            capture_tag: 0,
            value: target,
        },
    ];
    for (index, keyword) in keywords.iter().enumerate() {
        let tag = u16::try_from(index + 1).ok()?;
        let value = Register::new(tag + 1, ValueType::Int);
        captures.push(vizier_rules::CaptureSpec {
            tag,
            kind: vizier_rules::CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        });
        operations.push(Operation::ConstInt {
            out: value,
            value: keyword.runtime_tag(),
        });
        operations.push(Operation::Capture {
            capture_tag: tag,
            value,
        });
    }
    operations.extend([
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
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures,
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    })
}

pub(crate) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let keywords = keywords(spec)?;
    keywords
        .iter()
        .enumerate()
        .map(|(index, _)| {
            let tag = u16::try_from(index + 1).ok()?;
            let value = Register::new(0, ValueType::Int);
            Some(Program {
                version: IR_VERSION,
                continuation_version: CONTINUATION_VERSION,
                kind: ProgramKind::ContinuousContribution,
                parameters: Vec::new(),
                captures: crate::compiler_continuous_captures::target_value_effect_captures(tag),
                required_capabilities: BTreeSet::new(),
                operations: vec![
                    Operation::LoadCapture {
                        out: value,
                        capture_tag: tag,
                    },
                    Operation::EmitContribution {
                        kind: ContributionKind::RemoveKeyword,
                        inputs: vec![value],
                    },
                    Operation::Return,
                ],
            })
        })
        .collect()
}
