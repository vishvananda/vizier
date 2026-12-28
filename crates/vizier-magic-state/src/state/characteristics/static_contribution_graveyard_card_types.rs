use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, MagicState, ObjectId, ObjectRole,
    ZoneKind, derive_before_power_toughness,
};
use vizier_core::CheckedI64;

pub(super) fn count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<CheckedI64, CharacteristicError> {
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    crate::state::profile::record_characteristic_count_scan(state.objects().len());
    let source_game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let objects = state.objects().iter().collect::<Vec<_>>();
    let count = vizier_engine::query_distinct::count_all(
        objects,
        None,
        |(candidate_id, candidate_state)| {
            if candidate_state.is_token()
                || candidate_state.game != source_game
                || !matches!(&candidate_state.role, ObjectRole::ZoneCard)
                || state
                    .instances
                    .get(source_game)
                    .and_then(|game| game.regions.get(candidate_state.location.region))
                    .is_none_or(|region| region.kind != ZoneKind::Graveyard)
            {
                return Ok(None);
            }
            let candidate = derive_before_power_toughness(state, catalog, rules, candidate_id)?;
            Ok(Some(candidate.type_line.card_types))
        },
    )
    .map_err(|error| match error {
        vizier_engine::query_scan::Error::Query(error) => error,
        vizier_engine::query_scan::Error::CollectionBound
        | vizier_engine::query_scan::Error::Overflow => CharacteristicError::NumericOverflow,
    })?;
    Ok(CheckedI64::new(count))
}
