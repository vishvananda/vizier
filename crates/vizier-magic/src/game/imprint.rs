//! Resolving a linked exiler records its origin beside the exile successor.
use super::{EngineFault, MagicEngine};
use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RegionPlacement, RuleQueryEffect, RuleQueryKind, RulesSource, StackAbilityState, TargetRef,
    TypedValue, ZoneChangeRequest, ZoneKind,
};

pub(super) fn is_exiler(ability: &vizier_content_magic::AbilityDefinition) -> bool {
    ability
        .link
        .is_some_and(|link| link.role == vizier_content_magic::AbilityLinkRole::Exiler)
}

pub(super) fn begin(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    target: &TargetRef,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let TargetRef::Object(target) = target else {
        return Ok(Vec::new());
    };
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let link = definition
        .link
        .filter(|_| is_exiler(definition))
        .ok_or(EngineFault::AbilityDefinition)?;
    let [TypedValue::Object(origin)] = ability.captured.as_slice() else {
        return Err(EngineFault::AbilityDefinition);
    };
    let request = ZoneChangeRequest::move_to(
        *target,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = engine
        .zone_batch(&[request])
        .map_err(|_| EngineFault::ZoneChange)?;
    let card = batch
        .transitions
        .first()
        .and_then(|transition| transition.successors.first())
        .filter(|successor| successor.object.location == engine.location(ZoneKind::Exile, None))
        .map(|successor| successor.object.id);
    let mut mutations = vec![MagicEventKind::ZoneChanged(batch)];
    // The record of the source takes the card too (rule 607.2a), for an
    // ability of the card that reads "cards exiled with" it.
    if let Some(card) = card
        && let Some(holder) =
            super::exile_record::source_holder(&engine.pack, ability.definition, &ability.source)
        && let Some(record) = super::exile_record::entries(&engine.state, holder, &[card])
    {
        mutations.push(record);
    }
    if let Some(card) = card
        && let ObjectReference::Live(source) = &ability.source
        && engine.state.active_object(*source).is_some()
    {
        mutations.push(MagicEventKind::EffectCreated(Box::new(EffectState {
            id: effect_ids.next().ok_or(EngineFault::EffectIdentity)?,
            game: engine.state.active_game_id(),
            flow: Some(engine.active_flow_id()),
            source: RulesSource::Object(ability.source.clone()),
            controller: Some(ability.controller),
            created_at: engine.state.next_timestamp,
            duration: Duration::WhileSource(ability.source.clone()),
            program: ability.program,
            kind: EffectKind::Query(RuleQueryEffect {
                kind: RuleQueryKind::Permission,
                query: crate::state::imprint::LINKED_CARD,
                predicate: None,
                priority: 0,
            }),
            captured: vec![
                TypedValue::Object(ObjectReference::Live(card)),
                TypedValue::Integer(i64::from(link.group).into()),
                TypedValue::Object(origin.clone()),
            ],
        })));
    }
    Ok(mutations)
}

pub(super) fn activation_origin(
    engine: &MagicEngine,
    activation: super::AbilityActivation,
    definition: &vizier_content_magic::AbilityDefinition,
) -> Option<ObjectReference> {
    let source = activation.source;
    let intrinsic = super::effective_ability_identity::intrinsic_ability_ids(
        engine.pack.catalog(),
        &engine.state.active_object(source)?.representation,
    )?;
    if intrinsic.contains(&definition.id) && activation.ability_ordinal == definition.ordinal {
        return Some(ObjectReference::Live(source));
    }
    let current = engine.current_characteristics(source).ok()?;
    let mut donors = Vec::new();
    for id in &current.abilities {
        let ability = engine.pack.catalog().ability(*id)?;
        if ability.link.is_some_and(|link| link.role == vizier_content_magic::AbilityLinkRole::LinkedReference)
            && ability.static_contributions.iter().any(|part| engine.pack.catalog().program(part.program).is_some_and(|program| matches!(vizier_content_magic::decode_static_operation(program), Ok(vizier_content_magic::StaticOperation::GrantActivatedAbilitiesFromLinkedExile)))) {
            donors.extend(crate::state::imprint::granted_instances(&engine.state, engine.pack.catalog(), &engine.characteristic_rules, source, ability.link?.group).ok()?);
        }
    }
    let definitions = super::effective_ability_identity::with_effective_ordinals(
        engine.pack.catalog(),
        &current.abilities,
        &intrinsic,
    )?;
    let index = definitions
        .filter(|(ordinal, ability)| {
            ability.id == definition.id
                && !(intrinsic.contains(&ability.id) && *ordinal == ability.ordinal)
        })
        .position(|(ordinal, _)| ordinal == activation.ability_ordinal)?;
    donors
        .into_iter()
        .filter(|(id, _)| *id == definition.id)
        .nth(index)
        .map(|(_, origin)| origin)
}

#[cfg(test)]
#[path = "imprint_tests.rs"]
mod tests;
