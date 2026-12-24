use super::query::RulesQuery;
use vizier_content_magic::ProgramId;
use vizier_core::{ObjectId, PlayerId};

use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, RuleQueryEffect,
    RuleQueryKind, RuleTag, RulesSource, TurnIdRef, TypedValue,
};

pub(super) const CANT_BE_REGENERATED: RuleTag = RuleTag(42);
pub(super) const CANT_BE_REGENERATED_BY_SOURCE: RuleTag = RuleTag(43);

pub(super) fn effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    let engine = engine.into();
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id: effect_id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source_object.clone()),
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: CANT_BE_REGENERATED,
            predicate: None,
            priority: 0,
        }),
        captured: vec![TypedValue::Object(ObjectReference::Live(target))],
    }))
}

pub(super) fn cant_be_regenerated<'a>(engine: impl Into<RulesQuery<'a>>, target: ObjectId) -> bool {
    let engine = engine.into();
    engine.effects().any(|(_, effect)| {
        if !engine.duration_active(&effect.duration) {
            return false;
        }
        match effect.kind {
            EffectKind::Query(RuleQueryEffect {
                kind: RuleQueryKind::Restriction,
                query: CANT_BE_REGENERATED,
                ..
            }) => {
                effect.captured.first() == Some(&TypedValue::Object(ObjectReference::Live(target)))
            }
            EffectKind::Query(RuleQueryEffect {
                kind: RuleQueryKind::Restriction,
                query: CANT_BE_REGENERATED_BY_SOURCE,
                ..
            }) => {
                let Some(TypedValue::Object(source)) = effect.captured.first() else {
                    return false;
                };
                let target = ObjectReference::Live(target);
                super::evaluator::RuntimeQueries::object_has_permanent_type(
                    &engine,
                    &target,
                    vizier_content_magic::PermanentType::Creature,
                ) == Some(true)
                    && super::damage_history::matches_creature(engine, source, &target)
            }
            _ => false,
        }
    })
}
