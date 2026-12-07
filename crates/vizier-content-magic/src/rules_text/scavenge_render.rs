//! Decode scavenge from its graveyard cost, target and source-power program.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, ActivationSourceDisposition, ActivationTiming,
    DefinitionCatalog, TargetPredicate,
};
use vizier_rules::{
    IntegerComparison, Operation, Program, ProgramKind, ProposalKind, QueryKind, ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("scavenge cost, target and source power");
    let activation = validate(catalog, ability)?;
    if activation.dynamic_mana_cost.is_some() {
        return Err(invalid());
    }
    let cost = activation.mana_cost.ok_or_else(invalid)?;
    let mut cost_tokens = super::fragments::mana_cost_tokens(catalog, cost)?;
    if cost_tokens.is_empty() {
        cost_tokens.push(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(0)));
    }
    let mut tokens = vec![RulesTextToken::Text("Scavenge ".to_owned())];
    tokens.extend(cost_tokens.clone());
    if reminder {
        tokens.push(RulesTextToken::Text(" (".to_owned()));
        tokens.extend(cost_tokens);
        tokens.push(RulesTextToken::Text(", Exile this card from your graveyard: Put a number of +1/+1 counters equal to this card's power on target creature. Scavenge only as a sorcery.)".to_owned()));
    }
    Ok(tokens)
}

fn validate<'a>(
    catalog: &DefinitionCatalog,
    ability: &'a AbilityDefinition,
) -> Result<&'a crate::ActivationDefinition, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("scavenge cost, target and source power");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Graveyard]
        || activation.timing != ActivationTiming::Sorcery
        || activation.source_disposition != ActivationSourceDisposition::Exile
        || activation.taps_source
        || activation.untaps_source
        || activation.loyalty_cost.is_some()
        || activation.variable_mana_cost_counter.is_some()
        || activation.source_counter_cost.is_some()
        || activation.is_mana_ability
        || activation.notes_mana_kind_slot.is_some()
        || !activation.mana_kind_choices.is_empty()
        || !activation.mana_spend_restrictions.is_empty()
        || !activation.conditions.is_empty()
        || activation.tracking != crate::ActivationTracking::None
        || activation.authority != crate::ActivationAuthority::Controller
        || !ability.additional_costs.is_empty()
        || ability.targets.len() != 1
        || ability.targets[0].minimum != 1
        || ability.targets[0].maximum != 1
        || ability.targets[0].predicate != TargetPredicate::PermanentTypes(vec![creature])
        || !source_power_program(program)
    {
        return Err(invalid());
    }
    Ok(activation)
}

// Return the printed-reminder marker only after checking the complete typed grant.
fn validate_source_cost_grant(
    catalog: &DefinitionCatalog,
    contribution: &crate::StaticContribution,
    granted: &AbilityDefinition,
) -> Result<Option<bool>, RulesTextErrorKind> {
    if contribution.selector.object_relation
        != crate::StaticObjectRelation::CardsInSourceControllerGraveyard
    {
        return Ok(None);
    }
    let mechanic = super::artifact_animation_render::mechanic_name(catalog, granted);
    if !matches!(
        mechanic,
        Some("keyword.scavenge" | "keyword.scavenge.reminder")
    ) {
        return Ok(None);
    }
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("graveyard source-cost scavenge grant");
    let s = &contribution.selector;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if contribution.condition.is_some()
        || s.permanent_types != [creature]
        || !s.excluded_permanent_types.is_empty()
        || !s.subtypes.is_empty()
        || s.supertype.is_some()
        || s.color.is_some()
        || s.color_negated
        || s.controller != crate::StaticControllerScope::Any
        || s.tapped.is_some()
        || s.source_tapped.is_some()
        || s.with_counter.is_some()
        || s.attacking
        || s.blocking
    {
        return Err(invalid());
    }
    let activation = validate(catalog, granted)?;
    if activation.mana_cost.is_some()
        || activation.dynamic_mana_cost != Some(crate::ActivationManaCost::SourceObjectManaCost)
    {
        return Err(invalid());
    }
    Ok(Some(mechanic == Some("keyword.scavenge.reminder")))
}

/// Render the exact continuous grant using its selector and linked program, never source text.
pub(super) fn render_source_cost_grant(
    catalog: &DefinitionCatalog,
    contribution: &crate::StaticContribution,
    granted: &AbilityDefinition,
    reminder: bool,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some(printed_reminder) = validate_source_cost_grant(catalog, contribution, granted)? else {
        return Ok(None);
    };
    let mut tokens = vec![RulesTextToken::Text("Each creature card in your graveyard has scavenge. The scavenge cost is equal to its mana cost.".to_owned())];
    if reminder || printed_reminder {
        tokens.push(RulesTextToken::Text(" (Exile a creature card from your graveyard and pay its mana cost: Put a number of +1/+1 counters equal to that card's power on target creature. Scavenge only as a sorcery.)".to_owned()));
    }
    Ok(Some(tokens))
}

/// Whether a linked static contribution is the supported source-mana-cost
/// Scavenge grant, as proven by its typed selector and activation program.
#[must_use]
pub fn is_source_cost_scavenge_grant(
    catalog: &DefinitionCatalog,
    contribution: &crate::StaticContribution,
    granted: &AbilityDefinition,
) -> bool {
    matches!(
        validate_source_cost_grant(catalog, contribution, granted),
        Ok(Some(_))
    )
}

fn source_power_program(program: &Program) -> bool {
    let [target, source] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectPower,
            inputs,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: positive,
            left,
            right,
            comparison: IntegerComparison::GreaterThan,
        },
        Operation::ConstInt {
            out: counter,
            value: 1,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::Resolution
        && program.captures.is_empty()
        && target.value_type == ValueType::Target
        && source.value_type == ValueType::Object
        && target == validated
        && inputs == &[*source]
        && left == amount
        && right == zero
        && condition == positive
        && else_operations.is_empty()
        && then_operations
            == &[Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![*target, *counter, *amount],
            }]
}
