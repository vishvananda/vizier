//! Aura token admission and the Role state-based rule, using catalog subtype IDs.

use super::{EngineFault, MagicEngine};
use crate::state::{
    CardSubstrate, MagicState, ObjectRole, RegionPlacement, RelationEndpoint, RelationKind,
    ZoneChangeRequest, ZoneKind, derive_characteristics_shared,
};
use std::collections::BTreeMap;
use vizier_content_magic::{AbilityTrait, TargetPredicate, TokenDefId};
use vizier_core::ObjectId;

pub(super) fn can_attach_created(
    engine: &MagicEngine,
    definition: TokenDefId,
    aura: ObjectId,
    target: ObjectId,
    creator: vizier_core::PlayerId,
) -> Result<bool, EngineFault> {
    let token = engine
        .pack
        .catalog()
        .token(definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let predicate = token
        .abilities
        .iter()
        .filter_map(|id| engine.pack.catalog().ability(*id))
        .find(|ability| ability.traits.contains(&AbilityTrait::AuraSpell))
        .and_then(|ability| ability.targets.first())
        .map(|target| &target.predicate)
        .ok_or(EngineFault::AbilityDefinition)?;
    if engine.state.objects().get(target).is_none_or(
        |object| !matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    ) {
        return Ok(false);
    }
    let current = engine
        .current_characteristics(target)
        .map_err(|_| EngineFault::Characteristics)?;
    let TargetPredicate::PermanentTypes(types) = predicate else {
        return Err(EngineFault::AbilityDefinition);
    };
    Ok(types
        .iter()
        .any(|card_type| current.type_line.card_types.contains(card_type))
        && !super::protection::protected_from_qualities(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            target,
            token.colors,
            super::protection::ProtectionSource::Token(token, creator),
        )?
        && !crate::state::aura_attachment_prohibited(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            target,
            aura,
            false,
        )
        .map_err(|_| EngineFault::Characteristics)?)
}

pub(super) fn state_based_requests(
    state: &MagicState,
    queries: super::query_environment::RulesEnvironment<'_>,
    checked: bool,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let no_relations = state.relations().is_empty();
    if !checked
        && !crate::state::verifying_memos()
        && no_relations
        && !state.has_tokens_in(state.active_game_id())
    {
        return Ok(Vec::new());
    }
    // An unattached nontoken cannot fail either rule below. Include every
    // token and every attachment source: current subtypes are still derived,
    // so copied Roles and type-changing effects remain candidates.
    let mut candidates = state.token_objects_in(state.active_game_id());
    if !no_relations {
        candidates.extend(state.relations().iter().filter_map(|(_, relation)| {
            if relation.kind == RelationKind::Attachment
                && let RelationEndpoint::Object(source) = relation.from
            {
                Some(source)
            } else {
                None
            }
        }));
    }
    candidates.sort_unstable();
    candidates.dedup();
    let result = derive_requests(
        state,
        queries,
        candidates
            .into_iter()
            .filter_map(|id| state.active_object(id).map(|object| (id, object))),
    );
    if checked || crate::state::verifying_memos() {
        assert_eq!(
            result,
            derive_requests(state, queries, state.active_objects()),
            "Role candidates must match the complete state-based scan"
        );
    }
    result
}

fn derive_requests<'a>(
    state: &'a MagicState,
    queries: super::query_environment::RulesEnvironment<'_>,
    candidates: impl Iterator<Item = (ObjectId, &'a crate::state::ObjectState)>,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let (pack, rules) = (queries.pack, queries.rules);
    let aura_subtype = pack.catalog().registries.subtypes.id_for("Aura");
    let role_subtype = pack.catalog().registries.subtypes.id_for("Role");
    let battlefield = super::query::location(state, ZoneKind::Battlefield, None);
    let mut groups = BTreeMap::new();
    let mut requests = Vec::new();
    for (aura, object) in candidates {
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out || object.location != battlefield {
            continue;
        }
        let current = derive_characteristics_shared(state, pack.catalog(), rules, aura)
            .map_err(|_| EngineFault::Characteristics)?;
        let target = state.relations().iter().find_map(|(_, relation)| {
            (relation.kind == RelationKind::Attachment
                && relation.from == RelationEndpoint::Object(aura))
            .then_some(relation.to)
        });
        if let Some(CardSubstrate::Token { definition, .. }) = object
            .representation
            .card_like()
            .map(|card| &card.substrate)
            && aura_subtype.is_some_and(|subtype| current.type_line.subtypes.contains(&subtype))
            // The state-based check of every permanent covers a token copy
            // (`valid_aura_attachment`). A copy of a permanent that became an
            // Aura has the enchant ability of that effect, not a copied one.
            && object
                .representation
                .card_like()
                .is_some_and(|card| card.copy.is_none())
        {
            let predicate = pack
                .catalog()
                .token(*definition)
                .and_then(|token| {
                    token
                        .abilities
                        .iter()
                        .filter_map(|id| pack.catalog().ability(*id))
                        .find(|ability| ability.traits.contains(&AbilityTrait::AuraSpell))
                })
                .and_then(|ability| ability.targets.first())
                .map(|target| &target.predicate);
            let valid = match predicate {
                Some(predicate) => super::state_based::valid_aura_attachment_with_predicate(
                    state, queries, aura, predicate,
                )?,
                None => false,
            };
            if !valid {
                requests.push(to_graveyard(state, aura)?);
                continue;
            }
        }
        if role_subtype.is_some_and(|subtype| current.type_line.subtypes.contains(&subtype))
            && let Some(RelationEndpoint::Object(target)) = target
        {
            let key = (
                target,
                current.controller.ok_or(EngineFault::CreatureOwner)?,
            );
            let timestamp = permanent.battlefield_timestamp;
            let prior = groups.get(&key).copied();
            match prior {
                Some((old_timestamp, old)) if timestamp > old_timestamp => {
                    requests.push(to_graveyard(state, old)?);
                    groups.insert(key, (timestamp, aura));
                }
                Some(_) => requests.push(to_graveyard(state, aura)?),
                None => {
                    groups.insert(key, (timestamp, aura));
                }
            }
        }
    }
    Ok(requests)
}

fn to_graveyard(state: &MagicState, object: ObjectId) -> Result<ZoneChangeRequest, EngineFault> {
    let owner = super::query::owner(state, object).ok_or(EngineFault::CreatureOwner)?;
    Ok(ZoneChangeRequest::move_to(
        object,
        state.active_game_id(),
        super::query::location(state, ZoneKind::Graveyard, Some(owner)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    ))
}

#[cfg(test)]
#[path = "token_role_tests.rs"]
pub(crate) mod tests;
