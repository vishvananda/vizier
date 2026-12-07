use super::super::super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, effect_recipient,
};
use super::super::super::token::{RulesTextErrorKind, RulesTextToken};
use super::super::{AbilitySource, DefinitionCatalog};
use crate::{AbilityDefinition, NumberExpr, NumberQuery};
use vizier_rules::DurationKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let decoded = super::decode_pump(catalog, ability)?;
    let count = NumberExpr::Extension(NumberQuery::ControlledCreatureCount);
    if decoded.power != count
        || decoded.toughness != count
        || decoded.duration != DurationKind::UntilEndOfTurn
    {
        return Ok(None);
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.extend(effect_recipient(catalog, face, ability, true)?);
    output.text(" gets +1/+1 until end of turn for each creature you control.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(Some(output.finish()))
}
