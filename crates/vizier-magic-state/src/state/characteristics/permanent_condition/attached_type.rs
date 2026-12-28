use super::super::{
    CharacteristicError, CharacteristicRules, MagicState, permanent_set::derive_before_abilities,
};
use crate::state::{RelationEndpoint, RelationKind};
use vizier_content_magic::{CardTypeId, DefinitionCatalog};
use vizier_core::ObjectId;

pub(super) fn has_card_type(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    card_type: CardTypeId,
) -> Result<bool, CharacteristicError> {
    let Some(attached) = attached_object(state, source) else {
        return Ok(false);
    };
    let current = derive_before_abilities(state, catalog, rules, attached)?;
    Ok(current.type_line.card_types.contains(&card_type))
}

fn attached_object(state: &MagicState, source: ObjectId) -> Option<ObjectId> {
    state.relations().iter().find_map(|(_, relation)| {
        (relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(source))
        .then_some(relation.to)
        .and_then(|endpoint| match endpoint {
            RelationEndpoint::Object(object) => Some(object),
            _ => None,
        })
    })
}

pub(super) fn has_color(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    color: vizier_content_magic::ManaColor,
) -> Result<bool, CharacteristicError> {
    let Some(attached) = attached_object(state, source) else {
        return Ok(false);
    };
    Ok(derive_before_abilities(state, catalog, rules, attached)?
        .colors
        .contains(color))
}

pub(super) fn controller_controls_another(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    card_type: CardTypeId,
) -> Result<bool, CharacteristicError> {
    crate::state::note_board_read();
    let Some(attached) = attached_object(state, source) else {
        return Ok(false);
    };
    let current = derive_before_abilities(state, catalog, rules, attached)?;
    let Some(controller) = current.controller else {
        return Ok(false);
    };
    let game = state
        .objects()
        .get(attached)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    for (id, object) in state.objects().iter() {
        if id == attached
            || object.game != game
            || !matches!(object.role, crate::state::ObjectRole::Permanent(_))
        {
            continue;
        }
        let other = derive_before_abilities(state, catalog, rules, id)?;
        if other.controller == Some(controller) && other.type_line.card_types.contains(&card_type) {
            return Ok(true);
        }
    }
    Ok(false)
}
