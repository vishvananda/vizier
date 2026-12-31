//! Recognize the typed exalted trigger and its shared temporary stat modifier.
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_rules::{ActionKind, DurationKind, Operation, ProgramKind, ValueType};

/// Nonintrinsic rules payloads use this range plus the producing ability ordinal.
pub const EXALTED_COUNTER_ORDINAL: u32 = 0x0e00_0000;

pub(crate) fn is_counter_ordinal(ordinal: u32) -> bool {
    ordinal & 0xffff_0000 == EXALTED_COUNTER_ORDINAL
}

pub(crate) fn valid_counter_payload(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> bool {
    !is_counter_ordinal(ability.ordinal)
        || (catalog
            .intrinsic_abilities(ability.owner)
            .is_some_and(|ids| !ids.contains(&ability.id))
            && is_exalted_keyword(catalog, ability))
}

impl DefinitionCatalog {
    /// A counter grants the same trigger independently of which object put it
    /// there. Only a verified, nonprinted exalted program can supply it.
    #[must_use]
    pub fn exalted_counter_ability(&self) -> Option<crate::AbilityDefId> {
        let id = self.indexes.exalted_counter?;
        let ability = self.ability(id)?;
        valid_counter_payload(self, ability).then_some(id)
    }
}

#[must_use]
pub fn is_exalted_keyword(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let expected = TriggerDefinition {
        event: TriggerEventKind::AttackersDeclared,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::LoneAttacker,
        captures: Vec::new(),
        observation_condition: None,
    };
    if !crate::ability_contract::unstaged_metadata(ability)
        || ability.kind != AbilityKind::Triggered
        || ability.trigger.as_deref() != Some(&expected)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                continuous: ability.programs.continuous.clone(),
                ..AbilityPrograms::default()
            })
    {
        return false;
    }
    if !matches!(
        crate::rules_text::decode_pump(catalog, ability),
        Ok(crate::rules_text::DecodedPump {
            power: crate::NumberExpr::Constant(1),
            toughness: crate::NumberExpr::Constant(1),
            duration: DurationKind::UntilEndOfTurn,
        })
    ) {
        return false;
    }
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let [object, ability_parameter] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::AsTarget {
            out: target,
            input: object_input,
        },
        Operation::ConstInt {
            out: power,
            value: 1,
        },
        Operation::ConstInt {
            out: toughness,
            value: 1,
        },
        Operation::Capture {
            capture_tag: 0,
            value: target_capture,
        },
        Operation::Capture {
            capture_tag: 1,
            value: power_capture,
        },
        Operation::Capture {
            capture_tag: 2,
            value: toughness_capture,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: effect_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && object.value_type == ValueType::Object
        && ability_parameter.value_type == ValueType::Ability
        && object == object_input
        && target == target_capture
        && power == power_capture
        && toughness == toughness_capture
        && effect_inputs.as_slice() == [*ability_parameter, *duration]
}
