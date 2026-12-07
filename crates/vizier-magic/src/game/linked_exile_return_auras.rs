//! Aura entry is checked against the returned permanent, before any Aura moves.
use super::{
    CardPack, CharacteristicRules, EngineFault, MagicState, ObjectId, ObjectReference, ObjectRole,
    RelationEndpoint, ZoneChangeContext, ZoneChangeRequest,
};

pub(super) fn requests(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    tracked: &[ObjectReference],
    target: ObjectId,
    actor: Option<vizier_core::PlayerId>,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    if !state
        .objects()
        .get(target)
        .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)))
    {
        return Ok(Vec::new());
    }
    let mut requests = Vec::new();
    for reference in tracked.iter().skip(1) {
        let ObjectReference::Live(aura) = reference else {
            continue;
        };
        if !super::object_is_in_exile(state, *aura) {
            continue;
        }
        let owner = super::super::query::owner(state, *aura).ok_or(EngineFault::CreatureOwner)?;
        let Some(mut request) = super::return_request(state, pack, rules, *aura, owner, None)?
        else {
            continue;
        };
        if let Some(actor) = actor {
            request = request.with_battlefield_actor(actor);
        }
        let batch = crate::state::propose_zone_changes(
            state,
            &ZoneChangeContext {
                catalog: pack.catalog(),
                characteristic_rules: rules,
            },
            std::slice::from_ref(&request),
        )
        .map_err(|_| EngineFault::ZoneChange)?;
        let Some(successor) = batch
            .transitions
            .first()
            .and_then(|transition| transition.successors.first())
        else {
            continue;
        };
        let new_aura = successor.object.id;
        let mut preview = state.clone();
        crate::state::apply_zone_change_batch_in_event(&mut preview, &batch)
            .map_err(|_| EngineFault::ZoneChange)?;
        let queries = super::super::query_environment::RulesEnvironment::new(pack, rules, None);
        let Some(ability) = queries.query(&preview).aura_spell_ability(new_aura) else {
            continue;
        };
        let Some(group) = ability.targets.first() else {
            continue;
        };
        if super::super::state_based::valid_aura_target(
            &preview,
            queries,
            new_aura,
            &group.predicate,
            RelationEndpoint::Object(target),
        )? && !crate::state::aura_attachment_prohibited(
            &preview,
            pack.catalog(),
            rules,
            target,
            new_aura,
            false,
        )
        .map_err(|_| EngineFault::Characteristics)?
        {
            requests.push(request);
        }
    }
    Ok(requests)
}
