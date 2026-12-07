use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, MagicState, StaticOperation,
    derive_without_static, matching_static_contributions,
};
use crate::state::{RelationEndpoint, RelationKind};
use vizier_core::{ObjectId, PlayerId};

pub(crate) fn attached_attack_requirement_objects(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    restriction_player: Option<PlayerId>,
) -> Result<Vec<ObjectId>, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    let mut objects = Vec::new();
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        if contribution.operation != StaticOperation::AttacksAttachedControllerEachCombatIfAble
            || crate::state::ignored_restrictions::ignored(
                state,
                contribution.source,
                contribution.source_ability,
                restriction_player,
            )
        {
            continue;
        }
        let attached = state.relations().iter().find_map(|(_, relation)| {
            (relation.kind == RelationKind::Attachment
                && relation.from == RelationEndpoint::Object(contribution.source))
            .then_some(relation.to)
            .and_then(|endpoint| match endpoint {
                RelationEndpoint::Object(attached) => Some(attached),
                RelationEndpoint::Player(_)
                | RelationEndpoint::Component(_)
                | RelationEndpoint::Team(_)
                | RelationEndpoint::Region(_)
                | RelationEndpoint::Effect(_) => None,
            })
        });
        let Some(attached) = attached else {
            continue;
        };
        objects.push(attached);
    }
    Ok(objects)
}
