use vizier_content_magic::{
    AbilityAst, EffectSpec, PermanentType, SourceTapCondition, StructuredAbility, TargetSpec,
    TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerStep,
    TriggerSubject,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ability_ordinal, boolean_operand, permanent_type_operand};
use crate::ComplianceError;

pub(super) fn structured_static(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "enters_as_copy" {
        return Ok(None);
    }
    let [permanent_type, copy_colors, retain_companion_ability] = operation.operands.as_slice()
    else {
        return Err(ComplianceError::invalid(
            "local enter-as-copy operation requires a permanent type and two flags",
        ));
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::StaticEffects {
            active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
            effects: vec![EffectSpec::EntersAsCopy {
                permanent_type: permanent_type_operand(permanent_type)?,
                add_card_type: None,
                copy_colors: boolean_operand(copy_colors)?,
                retain_companion_ability: boolean_operand(retain_companion_ability)?,
            }],
            duration: Some(vizier_content_magic::EffectDuration::WhileSource),
        },
    }))
}

pub(super) fn structured_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "upkeep_source_controller_become_copy_target_creature" {
        return Ok(None);
    }
    if !operation.operands.is_empty() {
        return Err(ComplianceError::invalid(
            "local upkeep recopy operation takes no operands",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                step: Some(TriggerStep::Upkeep),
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
            targets: vec![TargetSpec {
                count_binding: vizier_content_magic::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
                distinct: true,
                chooser: vizier_content_magic::TargetChooser::AbilityController,
            }],
            mode_choice: None,
            effects: vec![EffectSpec::BecomeCopyTargetCreature],
            duration: None,
        },
    }))
}
