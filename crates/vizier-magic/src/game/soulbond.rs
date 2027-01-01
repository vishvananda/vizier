//! CR 702.95 pairing uses the graph's one symmetric Paired relation.
use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::state::{
    CharacteristicRules, Duration, MagicEventKind, MagicState, ObjectReference, ObjectRole,
    RelationEndpoint, RelationKind, RelationState, RulesSource, TargetRef, TypedValue, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

fn eligible(
    query: RulesQuery<'_>,
    object: ObjectId,
    controller: PlayerId,
) -> Result<bool, EngineFault> {
    let Some(state) = query.object(object) else {
        return Ok(false);
    };
    if state.location != query.location(ZoneKind::Battlefield, None)
        || !matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        || query.paired_partner(object).is_some()
    {
        return Ok(false);
    }
    let current = query
        .current_characteristics(object)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(current.controller == Some(controller)
        && query
            .pack
            .creature_type()
            .is_some_and(|kind| current.type_line.card_types.contains(&kind)))
}

/// A soulbond prompt concerns only battlefield creatures. Its candidates
/// are public, including for a recipient who cannot make this choice.
pub(super) fn public_choice(engine: &MagicEngine, object: ObjectId) -> bool {
    let Some(ability) = engine.rules_query().resolution_ability(object) else {
        return false;
    };
    engine
        .pack
        .catalog()
        .ability(ability.definition)
        .is_some_and(|definition| {
            definition.resolution_object_choice.is_some()
                && definition.trigger.as_ref().is_some_and(|trigger| {
                    trigger.intervening_condition
                        == Some(vizier_content_magic::TriggerConditionDefinition::SoulbondAvailable)
                })
        })
}

pub(super) fn partners(
    query: RulesQuery<'_>,
    source: &TargetRef,
    entering: &ObjectReference,
    controller: PlayerId,
) -> Result<Vec<TargetRef>, EngineFault> {
    let (TargetRef::Object(source), ObjectReference::Live(entering)) = (source, entering) else {
        return Ok(Vec::new());
    };
    if !eligible(query, *source, controller)? {
        return Ok(Vec::new());
    }
    let candidates = if source == entering {
        query
            .objects_in(query.location(ZoneKind::Battlefield, None))
            .to_vec()
    } else {
        vec![*entering]
    };
    let mut selected = Vec::new();
    for object in candidates {
        if object != *source && eligible(query, object, controller)? {
            selected.push(TargetRef::Object(object));
        }
    }
    Ok(selected)
}

pub(super) fn observation_holds(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    entering: &ObjectReference,
    controller: PlayerId,
) -> Result<bool, EngineFault> {
    let ObjectReference::Live(source) = source else {
        return Ok(false);
    };
    Ok(!partners(query, &TargetRef::Object(*source), entering, controller)?.is_empty())
}

pub(super) fn source_available(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: PlayerId,
) -> Result<bool, EngineFault> {
    observation_holds(query, source, source, controller)
}

pub(super) fn captured_condition(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: PlayerId,
    trigger: &vizier_content_magic::TriggerDefinition,
    captured: &[TypedValue],
) -> Result<bool, EngineFault> {
    if trigger.intervening_condition
        != Some(vizier_content_magic::TriggerConditionDefinition::SoulbondAvailable)
    {
        return Ok(true);
    }
    let Some(TypedValue::Object(entering)) = captured.first() else {
        return Err(EngineFault::ProgramEvaluation);
    };
    observation_holds(query, source, entering, controller)
}

pub(super) fn plan(
    engine: &MagicEngine,
    source: &TargetRef,
    chosen: &TargetRef,
    controller: PlayerId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let (TargetRef::Object(source), TargetRef::Object(chosen)) = (source, chosen) else {
        return Ok(());
    };
    if source == chosen
        || !eligible(engine.into(), *source, controller)?
        || !eligible(engine.into(), *chosen, controller)?
    {
        return Ok(());
    }
    let reserved = mutations
        .iter()
        .filter(|event| matches!(event, MagicEventKind::RelationCreated(_)))
        .count();
    let id = engine
        .state
        .relations()
        .next_ids_with_limit(reserved + 1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?
        .into_iter()
        .nth(reserved)
        .ok_or(EngineFault::Arena)?;
    mutations.push(MagicEventKind::RelationCreated(RelationState {
        id,
        game: engine.state.active_game_id(),
        kind: RelationKind::Paired,
        from: RelationEndpoint::Object(*source),
        to: RelationEndpoint::Object(*chosen),
        source: RulesSource::Object(ObjectReference::Live(*source)),
        created_at: engine.state.next_timestamp,
        duration: Duration::Permanent,
    }));
    Ok(())
}

pub(super) fn invalid_relations(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if state.relations().is_empty() {
        return Ok(Vec::new());
    }
    let mut changes = Vec::new();
    for (_, relation) in state.relations().iter() {
        if relation.game != state.active_game_id() {
            continue;
        }
        let (RelationKind::Paired, RelationEndpoint::Object(left), RelationEndpoint::Object(right)) =
            (relation.kind, relation.from, relation.to)
        else {
            continue;
        };
        let valid = |object| -> Result<Option<PlayerId>, EngineFault> {
            let Some(status) = state.objects().get(object) else {
                return Ok(None);
            };
            let ObjectRole::Permanent(_) = &status.role else {
                return Ok(None);
            };
            // Phasing does not end a pair. Control timestamps detect even a
            // simultaneous change of both creatures to the same new controller.
            let (_, since) =
                crate::state::derive_controller_since(state, pack.catalog(), rules, object)
                    .map_err(|_| EngineFault::Characteristics)?;
            if since.is_some_and(|since| since > relation.created_at) {
                return Ok(None);
            }
            let current =
                crate::state::derive_characteristics_shared(state, pack.catalog(), rules, object)
                    .map_err(|_| EngineFault::Characteristics)?;
            Ok(pack
                .creature_type()
                .filter(|kind| current.type_line.card_types.contains(kind))
                .and(current.controller))
        };
        let left_controller = valid(left)?;
        if left_controller.is_none() || left_controller != valid(right)? {
            changes.push(MagicEventKind::RelationRemoved {
                relation: relation.id,
                before: relation.clone(),
            });
        }
    }
    Ok(changes)
}

#[cfg(test)]
#[path = "soulbond_tests.rs"]
pub(crate) mod tests;
