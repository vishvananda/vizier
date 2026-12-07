//! The predefined Map abbreviation is admitted only for its full typed ability.
use crate::{
    AbilitySource, ActivationSourceDisposition, ActivationTiming, DefinitionCatalog, ManaCostExpr,
    TokenDefinition,
};

pub(super) fn is_map(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    token: &TokenDefinition,
) -> bool {
    let Some(artifact) = catalog.registries.card_types.id_for("Artifact") else {
        return false;
    };
    let Some(map) = catalog.registries.subtypes.id_for("Map") else {
        return false;
    };
    let [ability] = token.abilities.as_slice() else {
        return false;
    };
    let Some(ability) = catalog.ability(*ability) else {
        return false;
    };
    let Some(activation) = &ability.activation else {
        return false;
    };
    token.type_line.card_types == [artifact]
        && token.type_line.subtypes == [map]
        && token.type_line.supertypes.is_empty()
        && token.colors == crate::ColorSet::default()
        && token.power.is_none()
        && token.toughness.is_none()
        && token.keywords.is_empty()
        && activation.taps_source
        && activation.timing == ActivationTiming::Sorcery
        && activation.source_disposition == ActivationSourceDisposition::Sacrifice
        && activation.mana_cost.and_then(|id| catalog.cost(id))
            == Some(&ManaCostExpr {
                symbols: vec![crate::ManaSymbol::Generic(1)],
            })
        && super::explore_target_render::render(catalog, source, ability).is_ok()
}
