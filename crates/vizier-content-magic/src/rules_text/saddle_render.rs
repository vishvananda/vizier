use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, DefinitionCatalog, TotalPowerCost};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("saddle activation");
    let Some(TotalPowerCost::Saddle(minimum_power)) = catalog.total_power_cost(ability) else {
        return Err(invalid());
    };
    let mut output = TokenBuilder::default();
    output.text("Saddle ");
    let threshold = RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(minimum_power)),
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
