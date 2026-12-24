//! The `WarpExileSource` IR action resolves against one permanent incarnation.
use super::command::faulted;
use super::resolve::{InstantResolutionEffects, start_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    Duration, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RuleQueryEffect, RuleQueryKind, RulesSource, StackAbilityState, TargetRef, TypedValue,
    ZoneKind,
};
use vizier_core::ObjectId;

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    target: &TargetRef,
) -> MagicOutcome {
    let mut effects = InstantResolutionEffects {
        mutations: vec![start_resolving(engine, stack_object)],
        ..Default::default()
    };
    if let TargetRef::Object(object) = target
        && engine.state.objects().get(*object).is_some_and(|object| {
            object.location == engine.location(ZoneKind::Battlefield, None)
                && matches!(object.role, ObjectRole::Permanent(_))
        })
    {
        let Some(owner) = engine.owner(*object) else {
            return faulted(EngineFault::ZoneChange);
        };
        let request = match super::zone_move::plan(
            engine.rules_query(),
            target,
            engine.location(ZoneKind::Exile, None),
            ability.controller,
        ) {
            Ok(Some(request)) => request,
            Ok(None) => return faulted(EngineFault::ZoneChange),
            Err(error) => return faulted(error),
        };
        let effect = match engine
            .state
            .effects()
            .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        {
            Ok(ids) => ids[0],
            Err(_) => return faulted(EngineFault::EffectIdentity),
        };
        let reference = ObjectReference::Live(*object);
        effects
            .mutations
            .push(MagicEventKind::EffectCreated(Box::new(EffectState {
                id: effect,
                game: engine.state.active_game_id(),
                flow: Some(engine.active_flow_id()),
                source: RulesSource::Object(reference.clone()),
                controller: Some(owner),
                created_at: engine.rules_query().next_timestamp(),
                duration: Duration::Permanent,
                program: ability.program,
                kind: EffectKind::Query(RuleQueryEffect {
                    kind: RuleQueryKind::Permission,
                    query: super::warp::WARP_PERMISSION,
                    predicate: None,
                    priority: 0,
                }),
                captured: vec![
                    TypedValue::Object(reference),
                    TypedValue::Integer(vizier_core::CheckedI64::new(
                        i64::try_from(engine.active_flow().turn.turn.0)
                            .expect("bounded turn identity"),
                    )),
                ],
            })));
        effects.requests.push(request);
    }
    super::library_top_exile::finish_resolution_instant(meta, stack_object, engine, effects)
}
