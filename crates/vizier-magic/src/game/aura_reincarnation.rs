//! Aura return choices and their permanent type/ability modification.
use super::evaluator::{RuntimeLookup, RuntimeQueries};
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::{EngineFault, MagicEngine};
use crate::state::{
    AffectedSetPolicy, CHOSEN_PLAYER_DESIGNATION, CharacteristicEffectOperation,
    CharacteristicRules, ContinuousEffect, ContinuousLayer, DesignationOccurrenceId,
    DesignationState, Duration, EffectKind, EffectKindId, EffectState, LayerPart, MagicEventKind,
    RulesSource, TargetRef, TypedValue,
};
use crate::state::{MagicState, ObjectReference, ObjectRole, ZoneKind};
use vizier_core::ObjectId;

const NON_AURA: EffectKindId = EffectKindId(251);

pub(super) fn register(rules: &mut CharacteristicRules) {
    rules
        .register_effect_operation(NON_AURA, CharacteristicEffectOperation::BecomeNonAura)
        .expect("unique non-Aura operation");
}

pub(in crate::game) fn candidates(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    state: &MagicState,
) -> Result<Vec<ObjectReference>, EngineFault> {
    let Some(owner) = query.reference_owner(source) else {
        return Ok(Vec::new());
    };
    let graveyard = query.location(ZoneKind::Graveyard, Some(owner));
    let aura = match query.immediate_successor_in_region(source, graveyard) {
        RuntimeLookup::Present(ObjectReference::Live(aura)) => aura,
        RuntimeLookup::Present(ObjectReference::LastKnown(_)) | RuntimeLookup::Absent => {
            return Ok(Vec::new());
        }
        RuntimeLookup::Unavailable => return Err(EngineFault::ProgramEvaluation),
    };
    let creature = query
        .pack
        .creature_type()
        .ok_or(EngineFault::Characteristics)?;
    let environment =
        RulesEnvironment::new(query.pack, query.characteristic_rules, query.cost_regions);
    let mut result = Vec::new();
    for &object in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        let Some(ObjectRole::Permanent(permanent)) =
            query.object(object).map(|object| &object.role)
        else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = query
            .current_characteristics(object)
            .map_err(|_| EngineFault::Characteristics)?;
        if !current.type_line.card_types.contains(&creature) {
            continue;
        }
        let legal = super::state_based::aura_target_legal(
            state,
            environment,
            aura,
            &vizier_content_magic::TargetPredicate::PermanentTypes(vec![creature]),
            crate::state::RelationEndpoint::Object(object),
            false,
        )?;
        if legal {
            result.push(ObjectReference::Live(object));
        }
    }
    Ok(result)
}

pub(super) fn plan(
    engine: &MagicEngine,
    source: &super::core_action_plan::CoreActionSource<'_>,
    action: &super::evaluator::CoreActionEffect,
    sink: &mut super::core_action_plan::CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let super::evaluator::CoreActionEffect::RelocateWithAttachmentChoice {
        source: retained,
        chosen,
        player,
        ordinal,
        target: relocation_target,
        destination,
        controller,
        ability,
    } = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let query = engine.rules_query();
    let reference = super::trigger_reference::source_departure_capture(query, retained);
    let ObjectReference::Live(card) = reference else {
        return Ok(());
    };
    if retained != &source.source
        || chosen.len() > 1
        || *destination != query.location(ZoneKind::Battlefield, None)
        || *controller != source.controller
        || *relocation_target != TargetRef::Object(card)
        || query
            .reference_object(&source.stack_object)
            .and_then(|object| query.resolution_ability(object.id))
            .is_none_or(|definition| definition.definition != *ability)
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let owner = query.owner(card).ok_or(EngineFault::ProgramEvaluation)?;
    let Some(object) = query.object(card) else {
        return Ok(());
    };
    if object.location != query.location(ZoneKind::Graveyard, Some(owner)) {
        return Ok(());
    }
    let target = match chosen.as_slice() {
        [] => None,
        [ObjectReference::Live(id)] => Some(*id),
        _ => return Err(EngineFault::InvalidResolutionEffect),
    };
    let Some(mut request) = super::zone_move::plan_with_tapped(
        query,
        &TargetRef::Object(card),
        query.location(ZoneKind::Battlefield, None),
        source.controller,
        false,
    )?
    else {
        return Ok(());
    };
    super::entry_payment::refuse_unasked_request(&engine.pack, &engine.state, &request)?;
    if target.is_none() {
        request.entering_designations.push(DesignationState {
            id: DesignationOccurrenceId(engine.state.next_transaction.0),
            kind: CHOSEN_PLAYER_DESIGNATION,
            slot: 0,
            value: TypedValue::Player(*player),
            source: RulesSource::Object(source.source.clone()),
            created_at: engine.state.next_timestamp,
            duration: Duration::Permanent,
        });
    }
    let batch = engine
        .zone_batch(&[request])
        .map_err(|_| EngineFault::ZoneChange)?;
    let returned = batch
        .transitions
        .iter()
        .find(|row| row.old_object == card)
        .and_then(|row| row.successors.first())
        .filter(|row| row.object.location == query.location(ZoneKind::Battlefield, None))
        .map(|row| row.object.id);
    let Some(returned) = returned else {
        sink.mutations.push(MagicEventKind::ZoneChanged(batch));
        return Ok(());
    };
    if target.is_none() {
        // This is an entry modification: observers must see a non-Aura at the
        // return event, rather than seeing an Aura that loses its subtype later.
        // The transition below has already reserved the successor incarnation.
        let id = sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        sink.mutations
            .push(MagicEventKind::EffectCreated(Box::new(non_aura_effect(
                engine, source, returned, *ordinal, id,
            )?)));
    }
    sink.mutations.push(MagicEventKind::ZoneChanged(batch));
    if let Some(target) = target {
        sink.mutations
            .push(super::aura_resolution::attachment_event(
                engine, returned, target,
            )?);
    }
    Ok(())
}

fn non_aura_effect(
    engine: &MagicEngine,
    source: &super::core_action_plan::CoreActionSource<'_>,
    returned: ObjectId,
    ordinal: u32,
    id: crate::state::EffectId,
) -> Result<EffectState, EngineFault> {
    let query = engine.rules_query();
    let stack_object = query
        .reference_object(&source.stack_object)
        .ok_or(EngineFault::StackObject)?
        .id;
    let ability = query
        .resolution_ability(stack_object)
        .ok_or(EngineFault::AbilityDefinition)?;
    let catalog = engine.pack.catalog();
    let parent = catalog
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let granted = catalog
        .ability_on_owner(parent.owner, ordinal)
        .ok_or(EngineFault::AbilityDefinition)?;
    let enchant = catalog
        .abilities
        .iter()
        .filter(|row| row.owner == parent.owner)
        .find(|row| {
            row.traits
                .contains(&vizier_content_magic::AbilityTrait::AuraSpell)
        })
        .ok_or(EngineFault::AbilityDefinition)?
        .id;
    let reference = ObjectReference::Live(returned);
    let timestamp = engine.state.next_timestamp;
    let parts = [
        (ContinuousLayer::Type, NON_AURA, 0..0),
        (ContinuousLayer::Ability, super::licid::REMOVE_ABILITY, 0..1),
        (
            ContinuousLayer::Ability,
            super::command::GRANTED_ABILITY_EFFECT,
            1..3,
        ),
    ]
    .into_iter()
    .map(|(layer, operation, capture_range)| LayerPart {
        layer,
        operation,
        capture_range,
        timestamp,
        depends_on: Vec::new(),
        reads: Vec::new(),
        writes: Vec::new(),
    })
    .collect();
    Ok(EffectState {
        id,
        game: engine.state.active_game_id(),
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(reference.clone()),
        controller: Some(source.controller),
        created_at: timestamp,
        duration: Duration::WhileSource(reference.clone()),
        program: source.program,
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![reference.clone()]),
            duration_conditions: Vec::new(),
            parts,
        }),
        captured: vec![
            TypedValue::AbilityDefinition(enchant),
            TypedValue::Object(reference),
            TypedValue::AbilityDefinition(granted),
        ],
    })
}

#[cfg(test)]
#[path = "aura_reincarnation_tests.rs"]
mod tests;

#[cfg(test)]
pub(in crate::game) use tests::assert_return_contract;
