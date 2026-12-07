//! Decode the Saddle activation; the cost, timing and designation must agree.
use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AdditionalCostDefinition, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("saddle activation");
    let [
        AdditionalCostDefinition::TapCreaturesTotalPower {
            minimum_power,
            exclude_source: true,
        },
    ] = ability.additional_costs.as_slice()
    else {
        return Err(invalid());
    };
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let cost = activation
        .mana_cost
        .and_then(|id| catalog.cost(id))
        .ok_or_else(invalid)?;
    if !cost.symbols.is_empty()
        || activation.taps_source
        || activation.source_disposition != crate::ActivationSourceDisposition::None
        || activation.timing != crate::ActivationTiming::Sorcery
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::Resolution
        || source.value_type != ValueType::Target
        || !program.captures.is_empty()
        || !matches!(program.operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::BecomeSaddled, inputs, continuation_slot: None, item_bound: 1 }, Operation::Return] if inputs == &[*source])
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Saddle ");
    let threshold = RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(*minimum_power)),
        style: NumberStyle::Digits,
    });
    output.token(threshold.clone());
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?;
    if mechanic.external_id.ends_with(".reminder") {
        output.text(" (Tap any number of other creatures you control with total power ");
        output.token(threshold);
        output.text(
            " or more: This Mount becomes saddled until end of turn. Saddle only as a sorcery.)",
        );
    }
    Ok(output.finish())
}

/// Decorate the ordinary attack prefix after the typed body has been rendered.
/// This edits presentation only; the engine consumes the observation enum.
pub(super) fn annotate(tokens: &mut [RulesTextToken]) -> Result<(), RulesTextErrorKind> {
    for token in tokens {
        if let RulesTextToken::Text(text) = token
            && let Some(position) = text.find(" attacks")
        {
            text.insert_str(position + " attacks".len(), " while saddled");
            return Ok(());
        }
    }
    Err(RulesTextErrorKind::InvalidProgramShape(
        "saddled attack prefix",
    ))
}
