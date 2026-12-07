//! Haste from a spell cast through suspend persists until its controller changes.

use vizier_content_magic::DefinitionCatalog;

use super::{CurrentCharacteristics, ObjectRole, ObjectState, Representation, RuleTag};

pub const SUSPEND_CAST: RuleTag = RuleTag(70_264);

pub(super) fn apply(
    object: &ObjectState,
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) {
    let ObjectRole::Permanent(_) = &object.role else {
        return;
    };
    let Representation::CardLike(card) = &object.representation else {
        return;
    };
    if card.face.cast_method != Some(SUSPEND_CAST) {
        return;
    }
    if let Some(haste) = catalog.registries.keywords.id_for("Haste")
        && !current.keywords.contains(&haste)
    {
        current.keywords.push(haste);
    }
}
