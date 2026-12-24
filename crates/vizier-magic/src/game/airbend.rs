//! Airbend's Magic permission uses the canonical zone-change planner.
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::{EngineFault, MagicEngine};
use crate::state::{
    EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole, RuleQueryEffect,
    RuleQueryKind, RuleTag, RulesSource, TargetRef, TypedValue, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) const AIRBEND_CAST: RuleTag = RuleTag(701_650);

pub(super) fn can_cast(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    let query = engine.rules_query();
    let Some(card) = query.object(object) else {
        return false;
    };
    card.location == query.location(ZoneKind::Exile, None)
        && !card.is_token()
        && matches!(card.role, ObjectRole::ZoneCard)
        && query.owner(object) == Some(player)
        && query.effects().any(|(_, effect)| {
            let EffectKind::Query(permission) = &effect.kind else {
                return false;
            };
            let [TypedValue::Object(reference)] = effect.captured.as_slice() else {
                return false;
            };
            permission.query == AIRBEND_CAST
                && permission.kind == RuleQueryKind::Permission
                && effect.controller == Some(player)
                && query.duration_active(&effect.duration)
                && super::linked_exile_mana::current_exiled_card(query, reference)
                    == Some(ObjectReference::Live(object))
        })
}

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    target: &TargetRef,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let TargetRef::Object(object) = target else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let query = engine.rules_query();
    let Some(owner) = query.owner(*object) else {
        return Ok(());
    };
    let destination = query.location(ZoneKind::Exile, None);
    let Some(request) = super::zone_move::plan(query, target, destination, source.controller)?
    else {
        return Ok(());
    };
    if query
        .object(*object)
        .is_some_and(crate::state::ObjectState::is_token)
    {
        sink.requests.push(request);
        return Ok(());
    }
    let id = sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    let reference = ObjectReference::Live(*object);
    sink.mutations
        .push(MagicEventKind::EffectCreated(Box::new(EffectState {
            id,
            game: engine.state.active_game_id(),
            flow: Some(engine.active_flow_id()),
            source: RulesSource::Object(reference.clone()),
            controller: Some(owner),
            created_at: query.next_timestamp(),
            duration: crate::state::Duration::Permanent,
            program: source.program,
            kind: EffectKind::Query(RuleQueryEffect {
                kind: RuleQueryKind::Permission,
                query: AIRBEND_CAST,
                predicate: None,
                priority: 0,
            }),
            captured: vec![TypedValue::Object(reference)],
        })));
    sink.requests.push(request);
    Ok(())
}

#[cfg(test)]
#[path = "airbend_tests.rs"]
pub(crate) mod tests;
