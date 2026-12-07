use super::query::RulesQuery;
use vizier_content_magic::ProgramId;
use vizier_core::{ObjectId, PlayerId};

use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, RuleQueryEffect,
    RuleQueryKind, RuleTag, RulesSource, TurnIdRef, TypedValue,
};

pub(super) const CANT_BE_BLOCKED: RuleTag = RuleTag(41);
/// Its own tag: it shared 58 with "can't attack" and with "damage to this
/// can't be prevented", so each of the three read as the others.
pub(super) const CANT_BE_BLOCKED_BY_WALLS: RuleTag = RuleTag(60);
pub(super) const CAN_ATTACK_AS_THOUGH_NO_DEFENDER: RuleTag = RuleTag(56);

pub(super) fn effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    targeted_restriction_effect(
        engine,
        effect_id,
        source_object,
        controller,
        program,
        target,
        CANT_BE_BLOCKED,
    )
}

fn targeted_restriction_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: ObjectId,
    query: RuleTag,
) -> MagicEventKind {
    let engine = engine.into();
    MagicEventKind::EffectCreated(EffectState {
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
            query,
            predicate: None,
            priority: 0,
        }),
        captured: vec![TypedValue::Object(ObjectReference::Live(target))],
    })
}

pub(super) fn cant_be_blocked<'a>(engine: impl Into<RulesQuery<'a>>, attacker: ObjectId) -> bool {
    let engine = engine.into();
    super::rule_query_effect::restricts_object(engine, CANT_BE_BLOCKED, attacker)
}

pub(super) fn cant_be_blocked_by_walls_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    targeted_restriction_effect(
        engine,
        effect_id,
        source_object,
        controller,
        program,
        target,
        CANT_BE_BLOCKED_BY_WALLS,
    )
}

pub(super) fn cant_be_blocked_by_walls<'a>(
    engine: impl Into<RulesQuery<'a>>,
    attacker: ObjectId,
) -> bool {
    let engine = engine.into();
    super::rule_query_effect::restricts_object(engine, CANT_BE_BLOCKED_BY_WALLS, attacker)
}

pub(super) fn defender_exception_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    targeted_restriction_effect(
        engine,
        effect_id,
        source_object,
        controller,
        program,
        target,
        CAN_ATTACK_AS_THOUGH_NO_DEFENDER,
    )
}

pub(super) fn can_attack_as_though_no_defender<'a>(
    engine: impl Into<RulesQuery<'a>>,
    attacker: ObjectId,
) -> bool {
    let engine = engine.into();
    super::rule_query_effect::restricts_object(engine, CAN_ATTACK_AS_THOUGH_NO_DEFENDER, attacker)
}
