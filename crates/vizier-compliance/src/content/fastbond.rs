use vizier_content_magic::{
    AbilityAst, EffectSpec, SourceTapCondition, StructuredAbility, TriggerControllerScope,
    TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject,
};

use super::{ability_ordinal, positive_i64_operand, proto};
use crate::ComplianceError;
use crate::content_support::composed_static;

pub(super) fn static_ability(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "static_unlimited_land_plays" {
        return Ok(None);
    }
    if !operation.operands.is_empty() {
        return Err(ComplianceError::invalid(
            "local unlimited land-play permission takes no operands",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: composed_static(EffectSpec::StaticUnlimitedLandPlays),
    }))
}

pub(super) fn trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "land_play_after_first_damage_controller" {
        return Ok(None);
    }
    let [amount] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local later-land trigger requires one damage amount",
        ));
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::LandPlayed,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount: positive_i64_operand(amount, "local later-land damage amount")?,
                },
            }],
            duration: None,
        },
    }))
}
