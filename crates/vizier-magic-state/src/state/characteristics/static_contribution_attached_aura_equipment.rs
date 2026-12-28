use vizier_core::{CheckedI64, ObjectId};

pub(super) fn count(
    state: &super::MagicState,
    catalog: &super::DefinitionCatalog,
    rules: &super::CharacteristicRules,
    source: ObjectId,
) -> Result<CheckedI64, super::CharacteristicError> {
    count_matching(state, catalog, rules, source, true)
}

pub(super) fn count_equipment(
    state: &super::MagicState,
    catalog: &super::DefinitionCatalog,
    rules: &super::CharacteristicRules,
    source: ObjectId,
) -> Result<CheckedI64, super::CharacteristicError> {
    count_matching(state, catalog, rules, source, false)
}

fn count_matching(
    state: &super::MagicState,
    catalog: &super::DefinitionCatalog,
    rules: &super::CharacteristicRules,
    source: ObjectId,
    include_auras: bool,
) -> Result<CheckedI64, super::CharacteristicError> {
    let source_game = state
        .objects()
        .get(source)
        .ok_or(super::CharacteristicError::UnknownObject)?
        .game;
    let game = state
        .instances
        .get(source_game)
        .ok_or(super::CharacteristicError::UnknownObject)?;
    let aura_type = catalog.registries.card_types.id_for("Enchantment");
    let artifact_type = catalog.registries.card_types.id_for("Artifact");
    let aura_subtype = catalog.registries.subtypes.id_for("Aura");
    let equipment_subtype = catalog.registries.subtypes.id_for("Equipment");
    let mut count = 0_usize;
    for (candidate, candidate_state) in state.objects().iter() {
        if candidate_state.game != source_game {
            continue;
        }
        let super::ObjectRole::Permanent(permanent) = &candidate_state.role else {
            continue;
        };
        if permanent.phased_out
            || !state.relations().in_game(source_game).any(|(_, relation)| {
                relation.kind == crate::state::RelationKind::Attachment
                    && relation.from == crate::state::RelationEndpoint::Object(candidate)
                    && relation.to == crate::state::RelationEndpoint::Object(source)
            })
        {
            continue;
        }
        let region = game
            .regions
            .get(candidate_state.location.region)
            .ok_or(super::CharacteristicError::UnknownObject)?;
        if region.kind != super::ZoneKind::Battlefield {
            continue;
        }
        let current = super::derive_before_power_toughness(state, catalog, rules, candidate)?;
        let is_aura = include_auras
            && aura_type.is_some_and(|kind| current.type_line.card_types.contains(&kind))
            && aura_subtype.is_some_and(|kind| current.type_line.subtypes.contains(&kind));
        let is_equipment = artifact_type
            .is_some_and(|kind| current.type_line.card_types.contains(&kind))
            && equipment_subtype.is_some_and(|kind| current.type_line.subtypes.contains(&kind));
        if is_aura || is_equipment {
            count = count
                .checked_add(1)
                .ok_or(super::CharacteristicError::NumericOverflow)?;
        }
    }
    i64::try_from(count)
        .map(CheckedI64::new)
        .map_err(|_| super::CharacteristicError::NumericOverflow)
}
