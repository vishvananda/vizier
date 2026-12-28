//! Magic's card-type and graveyard hook for the shared finite count reducer.
use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, MagicState, ObjectId, ObjectRole,
    RegionScope, ZoneKind, card_owner, derive_before_power_toughness,
};
use vizier_core::CheckedI64;
use vizier_engine::query_aggregate::{self, Error, Reduction};

pub(super) fn count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<CheckedI64, CharacteristicError> {
    count_types(state, catalog, rules, source, &["Instant", "Sorcery"])
}

pub(super) fn count_types(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    card_types: &[&str],
) -> Result<CheckedI64, CharacteristicError> {
    let source_state = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let game = state
        .instances
        .get(source_state.game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let controller = derive_before_power_toughness(state, catalog, rules, source)?
        .controller
        .or_else(|| card_owner(state, source))
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let types: Vec<_> = card_types
        .iter()
        .filter_map(|name| catalog.registries.card_types.id_for(name))
        .collect();
    let cards: Vec<_> = state
        .objects()
        .iter()
        .filter(|(_, candidate)| {
            candidate.game == source_state.game
                && matches!(candidate.role, ObjectRole::ZoneCard)
                && !candidate.is_token()
                && game
                    .regions
                    .get(candidate.location.region)
                    .is_some_and(|region| {
                        region.kind == ZoneKind::Graveyard
                            && region.scope == RegionScope::Player(controller)
                    })
        })
        .map(|(id, _)| id)
        .collect();
    query_aggregate::integer(&cards, None, Reduction::Sum, |id| {
        if card_types.is_empty() {
            return Ok(Some(1));
        }
        let card = derive_before_power_toughness(state, catalog, rules, *id)?;
        Ok(types
            .iter()
            .any(|ty| card.type_line.card_types.contains(ty))
            .then_some(1))
    })
    .map(CheckedI64::new)
    .map_err(|error| match error {
        Error::Query(error) => error,
        Error::CollectionBound | Error::Overflow => CharacteristicError::NumericOverflow,
    })
}

pub(super) fn count_all(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<CheckedI64, CharacteristicError> {
    count_types(state, catalog, rules, source, &[])
}
