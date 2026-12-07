//! Entry recovery decodes its movement and source trigger from the typed catalog.
use super::fragments::{TokenBuilder, target_zone_card_phrase};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};
use super::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    ZoneChangeReasonFilter,
};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, QueryKind, RegionKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source entry spell-card recovery");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || trigger.step.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.exclude_source
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || !matches!(&target.predicate, TargetPredicate::SourceControllerZoneCards { zone: AbilityZone::Graveyard, card_types } if !card_types.is_empty())
    {
        return Err(invalid());
    }
    validate_movement(resolution_program(catalog, ability)?)?;
    let mut output = TokenBuilder::default();
    if append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?
        != SimpleTriggerContext::SourceEnters
    {
        return Err(invalid());
    }
    output.text(", return target ");
    output.extend(target_zone_card_phrase(catalog, target, "from")?);
    output.text(" to your hand.");
    Ok(output.finish())
}

fn validate_movement(program: &Program) -> Result<(), RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("announced target to its owner's hand");
    let [target, controller, ability] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ValidateTarget {
            target: moved,
            target_spec: 1,
        },
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(hand_owner),
        },
        Operation::ConstInt {
            out: ordinal,
            value: 0,
        },
        Operation::ConstBool {
            out: grant,
            value: false,
        },
        Operation::ConstBool {
            out: exile,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::RelocateObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || target.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || ability.value_type != ValueType::Ability
        || moved != target
        || owner_inputs.as_slice() != [*target]
        || owner != hand_owner
        || inputs.as_slice()
            != [
                *target,
                *hand,
                *controller,
                *ability,
                *ordinal,
                *grant,
                *exile,
            ]
    {
        return Err(invalid());
    }
    Ok(())
}
