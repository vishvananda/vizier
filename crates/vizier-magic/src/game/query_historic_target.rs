use vizier_content_magic::{CardTypeId, DefinitionCatalog, SubtypeId, SupertypeId};
use vizier_core::ObjectId;

use super::query::RulesQuery;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HistoricStatus {
    Historic,
    NotHistoric,
}

pub(super) fn status(
    catalog: &DefinitionCatalog,
    card_types: &[CardTypeId],
    supertypes: &[SupertypeId],
    subtypes: &[SubtypeId],
) -> HistoricStatus {
    if line_is_historic(catalog, card_types, supertypes, subtypes) {
        HistoricStatus::Historic
    } else {
        HistoricStatus::NotHistoric
    }
}

pub(super) fn matches(engine: RulesQuery<'_>, object: ObjectId) -> bool {
    if !engine
        .object(object)
        .is_some_and(|value| matches!(value.role, crate::state::ObjectRole::Permanent(_)))
    {
        return false;
    }
    engine
        .current_characteristics_shared(object)
        .is_ok_and(|characteristics| {
            line_is_historic(
                engine.pack.catalog(),
                &characteristics.type_line.card_types,
                &characteristics.type_line.supertypes,
                &characteristics.type_line.subtypes,
            )
        })
}

pub(super) fn line_is_historic(
    catalog: &DefinitionCatalog,
    card_types: &[CardTypeId],
    supertypes: &[SupertypeId],
    subtypes: &[SubtypeId],
) -> bool {
    catalog
        .registries
        .card_types
        .id_for("Artifact")
        .is_some_and(|artifact| card_types.contains(&artifact))
        || catalog
            .registries
            .supertypes
            .id_for("Legendary")
            .is_some_and(|legendary| supertypes.contains(&legendary))
        || catalog
            .registries
            .subtypes
            .id_for("Saga")
            .is_some_and(|saga| subtypes.contains(&saga))
}
