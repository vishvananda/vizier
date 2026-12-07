use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, source_subject,
};
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, ManaColor, ManaKind, ManaSymbol};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("counter-paid targeted mana and conversion");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let color = crate::counter_mana_convert_program::decode(program).ok_or_else(invalid)?;
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    if activation.is_mana_ability
        || ability.targets.len() != 1
        || ability.targets[0].predicate != crate::TargetPredicate::Player
        || activation.mana_spend_restrictions != ability.resolution_mana_spend_restrictions
        || ability.resolution_mana_spend_restrictions.is_empty()
        || !matches!(
            ability.additional_costs.as_slice(),
            [crate::AdditionalCostDefinition::RemoveCounters { .. }]
        )
    {
        return Err(invalid());
    }
    let kind = match color {
        ManaColor::White => ManaKind::White,
        ManaColor::Blue => ManaKind::Blue,
        ManaColor::Black => ManaKind::Black,
        ManaColor::Red => ManaKind::Red,
        ManaColor::Green => ManaKind::Green,
        ManaColor::Colorless => ManaKind::Colorless,
    };
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target player adds that much ");
    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
    output.text(".");
    output.extend(activation_suffix(catalog, face, activation));
    output.text(" Convert ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(".");
    Ok(output.finish())
}
