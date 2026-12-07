use super::super::{
    CharacteristicError, CharacteristicRules, MagicState, permanent_set::derive_before_abilities,
};
use crate::state::{ObjectRole, RelationEndpoint, RelationKind};
use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

pub(super) fn has_other_aura(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<bool, CharacteristicError> {
    crate::state::note_board_read();
    let Some(attached) = state.relations().iter().find_map(|(_, relation)| {
        (relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(source))
        .then_some(relation.to)
        .and_then(|endpoint| match endpoint {
            RelationEndpoint::Object(object) => Some(object),
            RelationEndpoint::Component(_)
            | RelationEndpoint::Player(_)
            | RelationEndpoint::Team(_)
            | RelationEndpoint::Region(_)
            | RelationEndpoint::Effect(_) => None,
        })
    }) else {
        return Ok(false);
    };
    let (Some(enchantment), Some(aura)) = (
        catalog.registries.card_types.id_for("Enchantment"),
        catalog.registries.subtypes.id_for("Aura"),
    ) else {
        return Ok(false);
    };
    for (_, relation) in state.relations().iter() {
        if relation.kind != RelationKind::Attachment
            || relation.to != RelationEndpoint::Object(attached)
        {
            continue;
        }
        let other = match relation.from {
            RelationEndpoint::Object(object) => object,
            RelationEndpoint::Component(_)
            | RelationEndpoint::Player(_)
            | RelationEndpoint::Team(_)
            | RelationEndpoint::Region(_)
            | RelationEndpoint::Effect(_) => continue,
        };
        if other == source
            || !state
                .objects()
                .get(other)
                .is_some_and(|object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out))
        {
            continue;
        }
        let current = derive_before_abilities(state, catalog, rules, other)?;
        if current.type_line.card_types.contains(&enchantment)
            && current.type_line.subtypes.contains(&aura)
        {
            return Ok(true);
        }
    }
    Ok(false)
}
