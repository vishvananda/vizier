//! The death shorthand is reserved for creatures (CR 700.4).
use crate::{AbilitySource, DefinitionCatalog};

pub(in crate::rules_text) fn event(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    attached_source_type: Option<crate::CardTypeId>,
) -> &'static str {
    let is_creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .is_some_and(|kind| {
            face.type_line.card_types.contains(&kind) || attached_source_type == Some(kind)
        });
    if is_creature {
        " dies"
    } else {
        " is put into a graveyard from the battlefield"
    }
}
