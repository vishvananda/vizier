//! Cast-trigger composition over ordinary control, untap, base-stat and ability grants.
use crate::{AbilitySpec, EffectDuration, EffectPlayer, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{Operation, Program};

fn parts(spec: &AbilitySpec) -> Option<AbilitySpec> {
    if spec.kind != crate::AbilityKind::Triggered
        || spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || !matches!(
            spec.effects.as_slice(),
            [
                EffectSpec::SetController {
                    recipient: EffectRecipient::Target,
                    controller: EffectPlayer::AbilityController
                },
                EffectSpec::SetTapped {
                    recipient: EffectRecipient::Target,
                    tapped: false
                },
                ..
            ]
        )
        || !spec.effects.iter().any(|effect| {
            matches!(
                effect,
                EffectSpec::GiveAbility {
                    granted_mechanic: "keyword.annihilator",
                    ..
                }
            )
        })
    {
        return None;
    }
    let mut control = spec.clone();
    control.effects.truncate(1);
    Some(control)
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    parts(spec)?;
    // The program states one group for each opponent, not for each player.
    if spec.targets.first()?.chooser == crate::TargetChooser::AbilityControllerForEachPlayer {
        return None;
    }
    Some(vizier_content_magic::annihilator_control_program::program(
        spec.targets.first()?.chooser == crate::TargetChooser::AbilityControllerForEachOpponent,
        base_values(spec),
    ))
}

pub(crate) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let control = parts(spec)?;
    let mut programs = crate::compiler_continuous_effect::contributions(&control);
    let capture = crate::compiler_continuous_captures::target_effect_captures()[0];
    for effect in &spec.effects[2..] {
        match effect {
            EffectSpec::GiveAbility {
                granted_ability_ordinal,
                ..
            } => programs.push(crate::compiler_ability_grant::independent_contribution(
                *granted_ability_ordinal,
            )),
            EffectSpec::GrantKeyword {
                keyword,
                recipient: EffectRecipient::Target,
            } => programs.push(
                crate::compiler_continuous_effect::constant_keyword_contribution_for_capture(
                    *keyword, capture,
                ),
            ),
            EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
                value:
                    crate::BasePowerToughnessValue::Fixed {
                        power: NumberExpr::Constant(power),
                        toughness: Some(NumberExpr::Constant(toughness)),
                    },
                recipient: EffectRecipient::Target,
            }) => {
                let _ = (power, toughness);
                programs.push(base_contribution());
            }
            _ => return None,
        }
    }
    Some(programs)
}

fn base_values(spec: &AbilitySpec) -> Option<(i64, i64)> {
    spec.effects.iter().find_map(|effect| match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
            value:
                crate::BasePowerToughnessValue::Fixed {
                    power: NumberExpr::Constant(power),
                    toughness: Some(NumberExpr::Constant(toughness)),
                },
            recipient: EffectRecipient::Target,
        }) => Some((*power, *toughness)),
        _ => None,
    })
}

fn base_captures() -> Vec<vizier_rules::CaptureSpec> {
    let mut captures = crate::compiler_continuous_captures::effect_captures();
    for capture in &mut captures[1..] {
        capture.tag += 1;
    }
    captures
}

pub(crate) fn base_contribution() -> Program {
    let mut base = crate::compiler_continuous_effect::captured_base_power_toughness_contribution();
    base.captures = base_captures();
    for operation in &mut base.operations {
        if let Operation::LoadCapture { capture_tag, .. } = operation {
            *capture_tag += 1;
        }
    }
    base
}
