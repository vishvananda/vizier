//! Oracle Learn clauses lower to the shared typed keyword-action program.
use crate::{AbilityAst, AbilityKind, EffectSpec};
use vizier_rules::{Program, ProgramKind};
pub(super) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    if !matches!(effect, EffectSpec::Learn) {
        return None;
    }
    vizier_content_magic::learn_program(match kind {
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    })
}

#[cfg(test)]
#[path = "compiler_learn_tests.rs"]
pub(crate) mod tests;

pub(super) fn then_learn(
    (primary, syntax, mechanic): (AbilityAst, &'static str, &'static str),
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(mut primary) = primary else {
        return None;
    };
    let draw_or_life_gain = primary.targets.is_empty()
        && matches!(
            primary.effects.as_slice(),
            [crate::EffectSpec::Primitive(
                crate::EffectPrimitive::Draw {
                    recipient: crate::EffectRecipient::AbilityController,
                    ..
                } | crate::EffectPrimitive::LifeGain {
                    recipient: crate::EffectRecipient::AbilityController,
                    ..
                }
            )]
        );
    primary.effects.push(EffectSpec::Learn);
    let ast = AbilityAst::SpellEffects(primary);
    let spec = crate::AbilitySpec::from_ast(&ast);
    lower_composed(&spec)?;
    Some((
        ast,
        if draw_or_life_gain {
            "spell.learn"
        } else {
            syntax
        },
        if draw_or_life_gain {
            "card_flow.learn"
        } else {
            mechanic
        },
    ))
}

pub(super) fn lower_composed(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell {
        return None;
    }
    let prefix = match (spec.targets.is_empty(), spec.effects.as_slice()) {
        (
            true,
            [
                EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: crate::NumberExpr::Constant(value),
                    recipient: crate::EffectRecipient::AbilityController,
                }),
                EffectSpec::Learn,
            ],
        ) => Some(vizier_content_magic::LearnPrefix::Draw(*value)),
        (
            true,
            [
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                    amount: crate::NumberExpr::Constant(value),
                    recipient: crate::EffectRecipient::AbilityController,
                }),
                EffectSpec::Learn,
            ],
        ) => Some(vizier_content_magic::LearnPrefix::GainLife(*value)),
        _ => None,
    };
    if let Some(prefix) = prefix {
        return vizier_content_magic::learn_program_with_prefix(
            ProgramKind::Resolution,
            Some(prefix),
        );
    }

    let [.., EffectSpec::Learn] = spec.effects.as_slice() else {
        return None;
    };
    let mut primary_spec = spec.clone();
    primary_spec.effects.pop()?;
    let mut primary = crate::compiler::lower_one_effect_spec(&primary_spec)?;
    if primary.kind != ProgramKind::Resolution
        || primary.operations == [vizier_rules::Operation::Return]
    {
        return None;
    }
    let mut remaining_targets = primary_spec
        .targets
        .iter()
        .map(|target| usize::from(target.maximum))
        .sum::<usize>();
    let controller = primary
        .parameters
        .iter()
        .find(|parameter| {
            if matches!(
                parameter.value_type,
                vizier_rules::ValueType::Player | vizier_rules::ValueType::Target
            ) {
                if remaining_targets == 0 {
                    return parameter.value_type == vizier_rules::ValueType::Player;
                }
                remaining_targets -= 1;
            }
            false
        })
        .copied();
    let mut register_offset = crate::compiler_schedule::plan::maximum_register_index(&primary);
    let reusable_controller =
        controller.filter(|controller| primary.parameters.last() != Some(controller));
    let player = if let Some(controller) = reusable_controller {
        controller
    } else {
        register_offset = register_offset.checked_add(1)?;
        let player = vizier_rules::Register::new(register_offset, vizier_rules::ValueType::Player);
        primary.parameters.push(player);
        player
    };
    let learn = vizier_content_magic::learn_program_with_controller_at(
        ProgramKind::Resolution,
        None,
        player,
        register_offset,
    )?;
    if !matches!(
        primary.operations.pop(),
        Some(vizier_rules::Operation::Return)
    ) {
        return None;
    }
    primary
        .required_capabilities
        .extend(learn.required_capabilities);
    primary.operations.extend(learn.operations);
    Some(primary)
}

pub(crate) fn primary_spec(spec: &crate::AbilitySpec) -> Option<crate::AbilitySpec> {
    if spec.kind != AbilityKind::Spell
        || spec.effects.len() < 2
        || !matches!(spec.effects.last(), Some(EffectSpec::Learn))
    {
        return None;
    }
    let mut primary = spec.clone();
    primary.effects.pop()?;
    Some(primary)
}
