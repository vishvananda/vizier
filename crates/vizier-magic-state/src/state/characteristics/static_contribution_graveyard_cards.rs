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
    card_type: &str,
) -> Result<CheckedI64, CharacteristicError> {
    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
    crate::state::profile::record_characteristic_count_scan(state.objects().len());
    let card_type = catalog
        .registries
        .card_types
        .id_for(card_type)
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let source_game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let mut count = 0_usize;
    for (candidate_id, candidate_state) in state.objects().iter() {
        if candidate_state.game != source_game
            || !matches!(&candidate_state.role, ObjectRole::ZoneCard)
            || state
                .instances
                .get(source_game)
                .and_then(|game| game.regions.get(candidate_state.location.region))
                .is_none_or(|region| region.kind != ZoneKind::Graveyard)
        {
            continue;
        }
        let candidate = derive_before_power_toughness(state, catalog, rules, candidate_id)?;
        if candidate.type_line.card_types.contains(&card_type) {
            count = count
                .checked_add(1)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    i64::try_from(count)
        .map(CheckedI64::new)
        .map_err(|_| CharacteristicError::NumericOverflow)
}
