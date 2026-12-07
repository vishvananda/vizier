//! Delayed payloads that need no capture beyond their controller.
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, Program, ProgramKind};

use crate::{AbilityKind, EffectDuration, EffectRecipient, EffectSpec};

pub(super) fn capture_free_payload(effects: &[EffectSpec]) -> Option<Program> {
    use crate::{ResolutionNumberExpression, TriggerEffect, TriggerPlayer};

    if crate::compiler_delayed_life_gain::is_delayed_effects(effects) {
        return Some(crate::compiler_delayed_life_gain::trigger_program());
    }
    if let Some(counter) = crate::compiler_combat_partition::delayed_source_counter(effects) {
        return Some(crate::compiler_combat_partition::targeted_unblocked_counter_program(counter));
    }
    if let [
        EffectSpec::SacrificeBoundObject,
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
        },
    ] = effects
    {
        return (*amount > 0)
            .then(|| super::combat_sacrifice::sacrifice_controlled_source_then_damage(*amount));
    }
    let [effect] = effects else {
        return None;
    };
    match effect {
        EffectSpec::Cascade => crate::compiler_cascade::lower_effect(effect),
        EffectSpec::AuraReturn(
            vizier_rules::AttachedAuraReturnKind::SourceAuraToBattlefieldAttached,
        ) => Some(vizier_content_magic::delayed_aura_return::delayed_return_program()),
        EffectSpec::WarpExileSource => Some(crate::compiler_warp::payload()),
        EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage => {
            Some(crate::compiler_combat_partition::deal_power_damage_program())
        }
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: crate::NumberExpr::Constant(1),
            recipient: EffectRecipient::AbilityController,
        }) => Some(crate::compiler_numeric::player_draw_trigger(1)),
        EffectSpec::CreateToken {
            count: ResolutionNumberExpression::Constant(count),
            token,
        } if (1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(count) => {
            crate::compiler_token::normalize_token(token).ok()?;
            Some(crate::compiler_token::lower(
                &ResolutionNumberExpression::Constant(*count),
            ))
        }
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::GainLifeEqualToCapturedDamage {
                    player: TriggerPlayer::AbilityController,
                },
        } => Some(vizier_content_magic::delayed_damage_life_gain::payload_program()),
        EffectSpec::TriggerPlayerDraw {
            player: TriggerPlayer::AbilityController,
            count,
        } if (1..=u32::from(MAXIMUM_BOUNDED_ITEMS)).contains(count) => {
            crate::compiler_triggers::lower_effect(effect)
        }
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::GainLife {
                    player: TriggerPlayer::AbilityController,
                    amount,
                }
                | TriggerEffect::LoseLife {
                    player: TriggerPlayer::AbilityController,
                    amount,
                }
                | TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
        } if (1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(amount) => {
            crate::compiler_triggers::lower_effect(effect)
        }
        EffectSpec::SetTapped {
            tapped,
            recipient: EffectRecipient::Target,
        } => Some(crate::compiler_effects::set_tapped(*tapped, true)),
        EffectSpec::ChangeSourceCounters { .. }
        | EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            recipient: EffectRecipient::Source,
            ..
        }) => crate::compiler_source_counters::lower_effect(effect, AbilityKind::Triggered),
        EffectSpec::Pump {
            power: crate::NumberExpr::Constant(0),
            toughness: crate::NumberExpr::Constant(1),
            recipient: EffectRecipient::Source,
        } => Some(crate::compiler_continuous_effect::source_pump_resolution(
            &crate::NumberExpr::Constant(0),
            &crate::NumberExpr::Constant(1),
            EffectDuration::UntilEndOfTurn,
            ProgramKind::TriggerResolution,
        )),
        EffectSpec::SetController {
            recipient: EffectRecipient::Source,
            controller: crate::EffectPlayer::OpponentOfAbilityController,
        } => Some(vizier_content_magic::opponent_control_program::program()),
        EffectSpec::RelatedObjectsGainKeyword { keyword, selector }
            if selector.subject == EffectRecipient::Source
                && selector.relation == crate::ObjectRelationKind::CombatOpponent
                && selector.filters.is_empty() =>
        {
            Some(
                crate::compiler_continuous_effect::related_keyword_resolution(
                    *keyword,
                    selector,
                    &EffectDuration::UntilEndOfTurn,
                    ProgramKind::TriggerResolution,
                ),
            )
        }
        // A delayed companion has its controller and token definitions, but
        // no original target, resolution variable, or trigger-event object.
        _ => None,
    }
}
