//! Graveyard card counts use current types and exclude tokens and other zones.
use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, MagicState, ObjectId, ObjectRole,
    RegionScope, ZoneKind, derive_before_abilities,
};

pub(super) fn count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    filter: Option<&vizier_content_magic::PermanentSetPredicate>,
) -> Result<usize, CharacteristicError> {
    let object = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let controller = super::source_player(state, catalog, rules, source)?;
    let Some(controller) = controller else {
        return Ok(0);
    };
    let game = state
        .instances
        .get(object.game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let candidates = state.objects().iter().collect::<Vec<_>>();
    let count = vizier_engine::query_aggregate::integer(
        candidates,
        None,
        vizier_engine::query_aggregate::Reduction::Sum,
        |(id, candidate)| {
            if candidate.game != object.game
                || !matches!(candidate.role, ObjectRole::ZoneCard)
                || candidate.is_token()
                || !game
                    .regions
                    .get(candidate.location.region)
                    .is_some_and(|region| {
                        region.kind == ZoneKind::Graveyard
                            && region.scope == RegionScope::Player(controller)
                    })
            {
                return Ok(None);
            }
            // Unfiltered threshold does not need a characteristic query.
            let qualifies = match filter {
                Some(filter)
                    if filter.card_types.is_empty() && filter.required_subtypes.is_empty() =>
                {
                    true
                }
                Some(filter) => {
                    let types = derive_before_abilities(state, catalog, rules, id)?.type_line;
                    (filter.card_types.is_empty()
                        || filter
                            .card_types
                            .iter()
                            .any(|ty| types.card_types.contains(ty)))
                        && filter
                            .required_subtypes
                            .iter()
                            .all(|ty| types.subtypes.contains(ty))
                }
                None => is_permanent_card(
                    catalog,
                    &derive_before_abilities(state, catalog, rules, id)?
                        .type_line
                        .card_types,
                ),
            };
            Ok(qualifies.then_some(1))
        },
    )
    .map_err(|error| match error {
        vizier_engine::query_aggregate::Error::Query(error) => error,
        vizier_engine::query_aggregate::Error::Overflow
        | vizier_engine::query_aggregate::Error::CollectionBound => {
            CharacteristicError::NumericOverflow
        }
    })?;
    usize::try_from(count).map_err(|_| CharacteristicError::NumericOverflow)
}

fn is_permanent_card(
    catalog: &DefinitionCatalog,
    card_types: &[vizier_content_magic::CardTypeId],
) -> bool {
    [
        "Artifact",
        "Battle",
        "Creature",
        "Enchantment",
        "Land",
        "Planeswalker",
    ]
    .into_iter()
    .filter_map(|name| catalog.registries.card_types.id_for(name))
    .any(|id| card_types.contains(&id))
}

#[cfg(test)]
#[path = "graveyard_count_tests.rs"]
pub(crate) mod tests;
