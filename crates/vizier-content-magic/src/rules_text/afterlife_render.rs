//! Decode Afterlife from its source-death trigger, quantity and flying Spirit.
use super::decode::ProgramDecoder;
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("afterlife typed contract");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || trigger.object_filter.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.exclude_source
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || !trigger.captures.is_empty()
        || trigger.condition_program.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_sacrifice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(program)?;
    let crate::ResolutionNumberExpression::Constant(amount) = decoder.create_token_count()? else {
        return Err(invalid());
    };
    if u32::try_from(amount).is_err()
        || decoder.creates_tapped_token()?
        || !ordinary_token_program(program)
    {
        return Err(invalid());
    }
    let [token] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    let token = catalog.token(*token).ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let spirit = catalog
        .registries
        .subtypes
        .id_for("Spirit")
        .ok_or_else(invalid)?;
    let flying = catalog
        .registries
        .keywords
        .id_for("Flying")
        .ok_or_else(invalid)?;
    if token.colors.bits() != 0b00101
        || token.power != Some(NumberExpr::Constant(1))
        || token.toughness != Some(NumberExpr::Constant(1))
        || token.type_line.card_types != [creature]
        || token.type_line.subtypes != [spirit]
        || !token.type_line.supertypes.is_empty()
        || token.keywords != [flying]
        || !token.abilities.is_empty()
        || token.transform_into.is_some()
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(format!("Afterlife {amount}"))])
}

// Refuse additional effects and swapped recipients rather than hiding them
// behind the keyword. Register numbers themselves are not semantic.
fn ordinary_token_program(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{Operation, ProposalKind, ValueType};
    let [definition, controller] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ConstInt { out, .. },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    definition.value_type == ValueType::Definition
        && controller.value_type == ValueType::Player
        && inputs.as_slice() == [*definition, *controller, *out]
        && program.captures.is_empty()
}
