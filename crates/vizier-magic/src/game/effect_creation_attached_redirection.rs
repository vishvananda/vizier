use super::super::query::RulesQuery;
use super::EngineFault;
use crate::state::{
    ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE, DAMAGE_PREVENTION_REPLACEMENT_CLASS,
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference,
    ReplacementEffect, RulesSource, StackAbilityState, TargetRef, TurnIdRef, TypedValue,
};
use vizier_core::CheckedI64;
use vizier_rules::ProposalKind;

pub(super) fn push<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let engine = engine.into();
    let Some(attached) = crate::game::query::attached_object_for_reference(engine, &ability.source)
    else {
        return Ok(());
    };
    if engine.object(attached).is_none() {
        return Ok(());
    }
    let destination = match target {
        TargetRef::Player(player) => TypedValue::Player(*player),
        TargetRef::Object(object) => TypedValue::Object(ObjectReference::Live(*object)),
        TargetRef::Team(_) => return Err(EngineFault::UnsupportedTeamTarget),
    };
    let effect_id = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    mutations.push(MagicEventKind::EffectCreated(Box::new(EffectState {
        id: effect_id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(ability.source.clone()),
        controller: Some(ability.controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program: ability.program,
        kind: EffectKind::Replacement(ReplacementEffect {
            proposal_kind: ProposalKind::Damage,
            predicate: Some(ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE),
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            remaining: Some(CheckedI64::new(1)),
        }),
        captured: vec![
            TypedValue::Player(ability.controller),
            TypedValue::Object(ObjectReference::Live(attached)),
            destination,
        ],
    })));
    Ok(())
}
