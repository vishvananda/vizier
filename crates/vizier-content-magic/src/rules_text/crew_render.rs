use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, DefinitionCatalog, TotalPowerCost};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("crew activation");
    let Some(TotalPowerCost::Crew(minimum_power)) = catalog.total_power_cost(ability) else {
        return Err(invalid());
    };
    let mut output = TokenBuilder::default();
    let threshold = RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(minimum_power)),
        style: NumberStyle::Digits,
    });
    output.text("Crew ");
    output.token(threshold.clone());
    output.text(" (Tap any number of other untapped creatures you control with total power ");
    output.token(threshold);
    output.text(" or more: This Vehicle becomes an artifact creature until end of turn.)");
    Ok(output.finish())
}
