use vizier_content_magic::{
    AbilityAst, ActivationAuthority, ActivationSpec, ActivationTiming, ActivationTracking,
    CounterKind, EffectRecipient, EffectSpec, SourceCounterCostSpec, SourceTapCondition,
    StructuredAbility, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerStep,
    TriggerSubject,
};

use super::{ability_ordinal, positive_u32_operand, proto, rule_key_operand};
use crate::ComplianceError;
use crate::content_support::composed_activated;

pub(super) fn activated(
    index: usize,
    ability: &proto::AbilityDefinition,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "self_regenerate_removing_source_counter" {
        return Ok(None);
    }
    if ability.taps_source
        || ability
            .activation_mana_cost
            .as_ref()
            .is_none_or(|cost| !cost.requirements.is_empty())
    {
        return Err(ComplianceError::invalid(
            "local counter-paid regeneration cannot add a mana or tap cost",
        ));
    }
    let [counter, count] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local counter-paid regeneration requires a counter kind and count",
        ));
    };
    let counter = match rule_key_operand(counter) {
        Some("corpse") => CounterKind::Corpse,
        Some("vitality") => CounterKind::Vitality,
        _ => {
            return Err(ComplianceError::unsupported(
                "local counter-paid regeneration counter is unsupported",
            ));
        }
    };
    let count = positive_u32_operand(count, "local regeneration counter cost")?;
    if count != 1 {
        return Err(ComplianceError::unsupported(
            "local counter-paid regeneration requires one source counter",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: composed_activated(
            ActivationSpec {
                loyalty_cost: None,
                mana_cost: None,
                dynamic_mana_cost: None,
                variable_mana_cost_counter: None,
                variable_mana_cost_value: None,
                taps_source: false,
                untaps_source: false,
                active_zones: None,
                source_disposition: vizier_content_magic::ActivationSourceDisposition::None,
                source_counter_cost: Some(SourceCounterCostSpec { counter, count }),
                mana_ability: false,
                notes_mana_kind_slot: None,
                mana_kind_choices: Vec::new(),
                mana_spend_restrictions: Vec::new(),
                timing: ActivationTiming::Any,
                conditions: Vec::new(),
                graveyard_subtype: None,
                tracking: ActivationTracking::None,
                authority: ActivationAuthority::Controller,
                equip: false,
                resolution_payment: None,
                resolution_object_choice: None,
                resolution_objects: Vec::new(),
            },
            Vec::new(),
            vec![EffectSpec::Regenerate {
                recipient: EffectRecipient::Source,
                rider: None,
            }],
            None,
        ),
    }))
}

pub(super) fn trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "each_end_step_add_source_counters_for_creatures_died_this_turn" {
        return Ok(None);
    }
    let [counter] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local death-history counter trigger requires one counter kind",
        ));
    };
    if rule_key_operand(counter) != Some("corpse") {
        return Err(ComplianceError::unsupported(
            "local death-history counter trigger counter is unsupported",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                step: Some(TriggerStep::End),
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
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::AddSourceCountersForCreaturesDiedThisTurn {
                counter: CounterKind::Corpse,
            }],
            duration: None,
        },
    }))
}
