//! Bestow's type change is not copiable; it lasts only while the Aura is attached.
use super::{CurrentCharacteristics, MagicState, ObjectRole, RuleTag};
use crate::state::{RelationEndpoint, RelationKind};
use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

pub const BESTOW_CAST: RuleTag = RuleTag(70_2103);

pub(super) fn apply(
    state: &MagicState,
    object: ObjectId,
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) {
    let Some(value) = state.objects().get(object) else {
        return;
    };
    let Some(card) = value.representation.card_like() else {
        return;
    };
    if card.face.cast_method != Some(BESTOW_CAST) {
        return;
    }
    let active = match &value.role {
        ObjectRole::Spell(_) => true,
        ObjectRole::Permanent(_) => state.relations().iter().any(|(_, relation)| {
            relation.kind == RelationKind::Attachment
                && relation.from == RelationEndpoint::Object(object)
        }),
        _ => false,
    };
    if !active {
        return;
    }
    if let (Some(enchantment), Some(aura)) = (
        catalog.registries.card_types.id_for("Enchantment"),
        catalog.registries.subtypes.id_for("Aura"),
    ) {
        current.type_line.card_types = [enchantment].into();
        current.type_line.subtypes = [aura].into();
        current.power = None;
        current.toughness = None;
    }
}
