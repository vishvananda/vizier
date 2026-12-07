use super::super::{
    CharacteristicError, CharacteristicRules, MagicState, permanent_set::derive_before_abilities,
};
use crate::state::{RelationEndpoint, RelationKind};
use vizier_content_magic::DefinitionCatalog;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn controller(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<Option<PlayerId>, CharacteristicError> {
    let Some(attached) = state.relations().iter().find_map(|(_, relation)| {
        (relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(source))
        .then_some(relation.to)
        .and_then(|endpoint| match endpoint {
            RelationEndpoint::Object(object) => Some(object),
            _ => None,
        })
    }) else {
        return Ok(None);
    };
    derive_before_abilities(state, catalog, rules, attached).map(|current| current.controller)
}
