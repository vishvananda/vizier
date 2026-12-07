//! Compose normal and enhanced typed programs without inventing effect verbs.
use crate::compiler_program_sequence::{bind, sequence};
use crate::{AbilitySpec, EffectSpec};
use vizier_rules::{
    Capability, CaptureKind, CaptureSpec, Operation, Program, QueryKind, Register, ValueType,
};

const CONDITIONAL_KEYWORD_TARGET: u16 = 4;

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let (normal_spec, enhanced_spec) = super::branches(spec)?;
    let mut normal = sequence(&normal_spec)?;
    let mut enhanced = sequence(&enhanced_spec)?;
    if conditional_keyword(&normal_spec, &enhanced_spec) {
        // The ordinary pump creates the same characteristic effect without a
        // keyword target. Missing targets deliberately skip that contribution.
        let target = enhanced
            .parameters
            .iter()
            .find(|p| p.value_type == ValueType::Target)
            .copied()?;
        let capture = CaptureSpec {
            tag: CONDITIONAL_KEYWORD_TARGET,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        };
        enhanced.captures.push(capture);
        let action = enhanced.operations.iter().position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateContinuousEffect,
                    ..
                }
            )
        })?;
        enhanced.operations.insert(
            action,
            Operation::Capture {
                capture_tag: capture.tag,
                value: target,
            },
        );
    }
    let mut operations = bind(&mut normal, enhanced)?;
    if operations.pop()? != Operation::Return || normal.operations.pop()? != Operation::Return {
        return None;
    }
    let holds = Register::new(
        crate::compiler_schedule::plan::maximum_register_index(&Program {
            operations: operations.clone(),
            ..normal.clone()
        })
        .max(crate::compiler_schedule::plan::maximum_register_index(
            &normal,
        ))
        .checked_add(1)?,
        ValueType::Bool,
    );
    normal.required_capabilities.insert(Capability::StateQuery);
    let fallback = std::mem::take(&mut normal.operations);
    normal.operations = vec![
        Operation::Query {
            out: holds,
            kind: QueryKind::SpellCastDuringOwnMainPhase,
            inputs: Vec::new(),
        },
        Operation::If {
            condition: holds,
            then_operations: operations,
            else_operations: fallback,
        },
        Operation::Return,
    ];
    Some(normal)
}

fn conditional_keyword(normal: &AbilitySpec, enhanced: &AbilitySpec) -> bool {
    matches!(normal.effects.as_slice(), [EffectSpec::Pump { .. }])
        && matches!(
            enhanced.effects.as_slice(),
            [EffectSpec::Pump { .. }, EffectSpec::GrantKeyword { .. }]
        )
}

pub(crate) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let (normal, enhanced) = super::branches(spec)?;
    if conditional_keyword(&normal, &enhanced) {
        let mut contributions = crate::compiler_continuous_effect::contributions(&enhanced);
        for contribution in &mut contributions {
            if matches!(
                vizier_content_magic::decode_static_operation(contribution),
                Ok(vizier_content_magic::StaticOperation::GrantCapturedKeyword { .. })
            ) {
                contribution
                    .captures
                    .iter_mut()
                    .find(|capture| capture.value_type == ValueType::Target)?
                    .tag = CONDITIONAL_KEYWORD_TARGET;
            }
        }
        return Some(contributions);
    }
    if !enhanced.effects.iter().any(|effect| {
        matches!(
            effect,
            EffectSpec::GrantKeyword { .. } | EffectSpec::Pump { .. }
        )
    }) {
        return Some(Vec::new());
    }
    None
}
