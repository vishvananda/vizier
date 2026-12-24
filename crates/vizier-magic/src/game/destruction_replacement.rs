use super::query::RulesQuery;
use vizier_content_magic::ProgramId;
use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_rules::ProposalKind;

use crate::state::{
    DESTRUCTION_REMOVE_DAMAGE_CLASS, DESTRUCTION_REMOVE_DAMAGE_PREDICATE, Duration, EffectId,
    EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole, PredicateId,
    ReplacementClassId, ReplacementEffect, RulesSource, TypedValue,
};

pub(super) fn remove_damage_effect_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: ObjectId,
    duration: vizier_rules::DurationKind,
) -> MagicEventKind {
    let engine = engine.into();
    locked_one_shot_effect_event(
        engine,
        LockedOneShotEffectRequest {
            id,
            source,
            controller,
            program,
            target,
            duration: super::effect_creation::effect_duration(engine, duration, source, controller),
            predicate: DESTRUCTION_REMOVE_DAMAGE_PREDICATE,
            class: DESTRUCTION_REMOVE_DAMAGE_CLASS,
        },
    )
}

pub(super) struct LockedOneShotEffectRequest<'a> {
    pub(super) id: EffectId,
    pub(super) source: &'a ObjectReference,
    pub(super) controller: PlayerId,
    pub(super) program: ProgramId,
    pub(super) target: ObjectId,
    pub(super) duration: Duration,
    pub(super) predicate: PredicateId,
    pub(super) class: ReplacementClassId,
}

pub(super) fn locked_one_shot_effect_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    request: LockedOneShotEffectRequest<'_>,
) -> MagicEventKind {
    let engine = engine.into();
    let LockedOneShotEffectRequest {
        id,
        source,
        controller,
        program,
        target,
        duration,
        predicate,
        class,
    } = request;
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source.clone()),
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration,
        program,
        kind: EffectKind::Replacement(ReplacementEffect {
            proposal_kind: ProposalKind::ZoneMove,
            predicate: Some(predicate),
            priority: class,
            remaining: Some(CheckedI64::new(1)),
        }),
        captured: vec![TypedValue::Object(ObjectReference::Live(target))],
    }))
}

pub(super) fn remove_damage_mutations(
    query: RulesQuery<'_>,
    target: ObjectId,
) -> Option<Vec<MagicEventKind>> {
    let (effect_id, effect) = active_locked_one_shot(
        query,
        target,
        DESTRUCTION_REMOVE_DAMAGE_PREDICATE,
        DESTRUCTION_REMOVE_DAMAGE_CLASS,
    )?;
    remove_damage_from_shield(query, target, effect_id, effect)
}

pub(super) fn apply_damage_removal_shield(
    query: RulesQuery<'_>,
    target: ObjectId,
    shield: EffectId,
) -> Option<Vec<MagicEventKind>> {
    let effect = active_locked_effect(
        query,
        target,
        DESTRUCTION_REMOVE_DAMAGE_PREDICATE,
        DESTRUCTION_REMOVE_DAMAGE_CLASS,
        shield,
    )?;
    remove_damage_from_shield(query, target, shield, effect)
}

fn remove_damage_from_shield(
    query: RulesQuery<'_>,
    target: ObjectId,
    effect_id: EffectId,
    effect: &EffectState,
) -> Option<Vec<MagicEventKind>> {
    let object = query.object(target)?;
    let ObjectRole::Permanent(permanent) = &object.role else {
        return None;
    };
    let mut mutations = vec![MagicEventKind::EffectRemoved {
        effect: effect_id,
        before: Box::new(effect.clone()),
    }];
    if permanent.damage.marked != CheckedI64::ZERO
        || !permanent.damage.deathtouch_sources.is_empty()
        || permanent.damage.last_marked_at.is_some()
    {
        let mut after = permanent.damage.clone();
        after.marked = CheckedI64::ZERO;
        after.deathtouch_sources.clear();
        after.last_marked_at = None;
        mutations.push(MagicEventKind::DamageChanged {
            object: target,
            before: permanent.damage.clone(),
            after,
        });
    }
    Some(mutations)
}

pub(super) fn damage_removal_shields(
    query: RulesQuery<'_>,
    target: ObjectId,
) -> impl Iterator<Item = (EffectId, &EffectState)> {
    active_locked_one_shots(
        query,
        target,
        DESTRUCTION_REMOVE_DAMAGE_PREDICATE,
        DESTRUCTION_REMOVE_DAMAGE_CLASS,
    )
}

pub(super) fn active_locked_one_shot(
    query: RulesQuery<'_>,
    target: ObjectId,
    predicate: PredicateId,
    class: ReplacementClassId,
) -> Option<(EffectId, &EffectState)> {
    active_locked_one_shots(query, target, predicate, class).min_by_key(|(id, _)| *id)
}

pub(super) fn active_locked_one_shots(
    query: RulesQuery<'_>,
    target: ObjectId,
    predicate: PredicateId,
    class: ReplacementClassId,
) -> impl Iterator<Item = (EffectId, &EffectState)> {
    active_locked_target(query, target)
        .then(|| query.effects())
        .into_iter()
        .flatten()
        .filter(move |(_, effect)| matches_locked_effect(query, target, predicate, class, effect))
}

pub(super) fn active_locked_effect(
    query: RulesQuery<'_>,
    target: ObjectId,
    predicate: PredicateId,
    class: ReplacementClassId,
    shield: EffectId,
) -> Option<&EffectState> {
    if !active_locked_target(query, target) {
        return None;
    }
    query
        .effect(shield)
        .filter(|effect| matches_locked_effect(query, target, predicate, class, effect))
}

fn active_locked_target(query: RulesQuery<'_>, target: ObjectId) -> bool {
    query.object(target).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    )
}

fn matches_locked_effect(
    query: RulesQuery<'_>,
    target: ObjectId,
    predicate: PredicateId,
    class: ReplacementClassId,
    effect: &EffectState,
) -> bool {
    query.duration_active(&effect.duration)
        && effect.captured.first() == Some(&TypedValue::Object(ObjectReference::Live(target)))
        && matches_one_shot(&effect.kind, predicate, class)
}

fn matches_one_shot(kind: &EffectKind, predicate: PredicateId, class: ReplacementClassId) -> bool {
    let EffectKind::Replacement(replacement) = kind else {
        return false;
    };
    replacement.proposal_kind == ProposalKind::ZoneMove
        && replacement.predicate == Some(predicate)
        && replacement.priority == class
        && replacement
            .remaining
            .is_some_and(|remaining| remaining > CheckedI64::ZERO)
}
