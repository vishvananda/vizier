//! CR 702.151b: attached reconfigure Equipment is not a creature. This is
//! noncopiable and continues until detachment even if it loses its abilities.
use super::{CurrentCharacteristics, MagicState, ObjectRole};
use crate::state::{RelationEndpoint, RelationKind};
use vizier_content_magic::{AbilityTrait, DefinitionCatalog};
use vizier_core::ObjectId;

/// Inspect intrinsic copiable abilities, including copies, tokens and the active face.
/// Ability-removal effects do not end an already established attachment type change.
pub(crate) fn has_reconfigure(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &super::CharacteristicRules,
    object: ObjectId,
) -> bool {
    state
        .objects()
        .get(object)
        .and_then(|object| super::base_characteristics(object, catalog, rules).ok())
        .is_some_and(|current| has_trait(catalog, &current))
}

fn has_trait(catalog: &DefinitionCatalog, current: &CurrentCharacteristics) -> bool {
    current
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .any(|ability| ability.traits.contains(&AbilityTrait::Reconfigure))
}

pub(crate) fn remove_creature(catalog: &DefinitionCatalog, current: &mut CurrentCharacteristics) {
    if let Some(creature) = catalog.registries.card_types.id_for("Creature") {
        current.type_line.card_types.retain(|id| *id != creature);
    }
    super::type_change::remove_creature_subtypes(catalog, &mut current.type_line);
    current.power = None;
    current.toughness = None;
}

pub(super) fn apply(
    state: &MagicState,
    object: ObjectId,
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) {
    if !state
        .objects()
        .get(object)
        .is_some_and(|value| matches!(&value.role, ObjectRole::Permanent(_)))
        || !has_trait(catalog, current)
    {
        return;
    }
    if state.relations().iter().any(|(_, relation)| {
        relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(object)
    }) {
        remove_creature(catalog, current);
    }
}
