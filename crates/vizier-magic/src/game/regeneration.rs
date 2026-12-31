use vizier_content_magic::{ProgramId, StaticRestriction, decode_static_restriction};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::query::RulesQuery;
use crate::state::{
    CombatState, Duration, EffectId, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    REGENERATION_DESTROY_PREDICATE, REGENERATION_REPLACEMENT_CLASS, TargetRef, TurnIdRef,
};

/// The combat record as the mutations already staged in this batch leave it.
///
/// Combat is one shared record, and every regeneration removes its creature
/// from it. Two creatures regenerating in one batch, a pair of blocked
/// attackers with shields taking lethal damage in the same combat damage
/// step, each built a `CombatChanged` whose `before` was the record as it
/// stood at the start. The first applied, the second no longer matched what
/// it claimed to replace, and staging refused it: a bare
/// `EngineFault::EventApply` out of the state-based pass.
///
/// Threading this through one batch makes each event follow the last.
#[derive(Debug, Default)]
pub(super) struct CombatProgress {
    read: bool,
    combat: Option<CombatState>,
}

impl CombatProgress {
    pub(super) const fn new() -> Self {
        Self {
            read: false,
            combat: None,
        }
    }

    /// The record as it stands, read from the state the first time.
    fn current(&mut self, query: RulesQuery<'_>) -> Option<&CombatState> {
        if !self.read {
            self.combat = query.active_flow().combat.as_deref().cloned();
            self.read = true;
        }
        self.combat.as_ref()
    }
}

pub(super) fn shield_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    source: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: &TargetRef,
) -> Result<Option<MagicEventKind>, super::EngineFault> {
    let engine = engine.into();
    let TargetRef::Object(target) = *target else {
        return Err(super::EngineFault::UnsupportedTeamTarget);
    };
    if !engine.object(target).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    ) {
        return Ok(None);
    }
    let effect_id = effect_ids
        .next()
        .ok_or(super::EngineFault::EffectIdentity)?;
    let mut mutation = shield_event(engine, effect_id, source, controller, program, target);
    if let MagicEventKind::EffectCreated(effect) = &mut mutation {
        super::regeneration_reflexive::attach_rider(engine, effect)?;
    }
    Ok(Some(mutation))
}

pub(super) fn shield_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    let engine = engine.into();
    super::destruction_replacement::locked_one_shot_effect_event(
        engine,
        super::destruction_replacement::LockedOneShotEffectRequest {
            id,
            source,
            controller,
            program,
            target,
            duration: Duration::UntilEndOfTurn(TurnIdRef {
                game: engine.address().game,
                flow: engine.active_flow_id(),
                turn: engine.active_flow().turn.turn,
            }),
            predicate: REGENERATION_DESTROY_PREDICATE,
            class: REGENERATION_REPLACEMENT_CLASS,
        },
    )
}

/// Apply the eligible shield selected by the destruction planner.
pub(super) fn replacement_mutations(
    query: RulesQuery<'_>,
    target: ObjectId,
    effect_id: EffectId,
    combat: &mut CombatProgress,
) -> Option<Vec<MagicEventKind>> {
    let effect = super::destruction_replacement::active_locked_effect(
        query,
        target,
        REGENERATION_DESTROY_PREDICATE,
        REGENERATION_REPLACEMENT_CLASS,
        effect_id,
    )?;
    let remove =
        if crate::state::regeneration_receipt::rider(&effect.kind, &effect.captured).is_some() {
            MagicEventKind::RegenerationShieldUsed {
                effect: effect_id,
                before: Box::new(effect.clone()),
            }
        } else {
            MagicEventKind::EffectRemoved {
                effect: effect_id,
                before: Box::new(effect.clone()),
            }
        };
    let mut mutations = vec![remove];
    mutations.extend(regenerated(query, target, combat)?);
    Some(mutations)
}

/// What regeneration does to the permanent: tap it, remove its damage and
/// take it out of combat (rule 701.19a).
pub(super) fn regenerated(
    query: RulesQuery<'_>,
    target: ObjectId,
    combat: &mut CombatProgress,
) -> Option<Vec<MagicEventKind>> {
    let object = query.object(target)?;
    let ObjectRole::Permanent(permanent) = &object.role else {
        return None;
    };
    let mut mutations = Vec::new();
    if !permanent.tapped {
        let mut after = permanent.clone();
        after.set_tapped(true, query.next_timestamp());
        mutations.push(MagicEventKind::PermanentChanged {
            object: target,
            before: permanent.clone(),
            after,
            tapped_by: query.controller(target),
        });
    }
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
    if let Some(change) = combat_without(query, target, combat) {
        mutations.push(change);
    }
    Some(mutations)
}

/// Whether an ability of the permanent says to regenerate it when it would be
/// destroyed (rules 614.1a and 701.19c). The rule is never used up.
pub(super) fn by_rule(query: RulesQuery<'_>, target: ObjectId) -> Result<bool, super::EngineFault> {
    let catalog = query.pack.catalog();
    Ok(query
        .current_characteristics_shared(target)
        .map_err(|_| super::EngineFault::Characteristics)?
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .flat_map(|ability| ability.programs.continuous.iter().copied())
        .filter_map(|id| catalog.program(id))
        .any(|program| {
            matches!(
                decode_static_restriction(program),
                Ok(StaticRestriction::RegeneratesWhenDestroyed)
            )
        }))
}

pub(super) fn regeneration_shield(
    query: RulesQuery<'_>,
    target: ObjectId,
) -> Option<(EffectId, &EffectState)> {
    super::destruction_replacement::active_locked_one_shot(
        query,
        target,
        REGENERATION_DESTROY_PREDICATE,
        REGENERATION_REPLACEMENT_CLASS,
    )
}

pub(super) fn regeneration_shields(
    query: RulesQuery<'_>,
    target: ObjectId,
) -> impl Iterator<Item = (EffectId, &EffectState)> {
    super::destruction_replacement::active_locked_one_shots(
        query,
        target,
        REGENERATION_DESTROY_PREDICATE,
        REGENERATION_REPLACEMENT_CLASS,
    )
}

pub(super) fn combat_without(
    query: RulesQuery<'_>,
    target: ObjectId,
    progress: &mut CombatProgress,
) -> Option<MagicEventKind> {
    query.object(target)?;
    let flow = query.address().flow;
    let before = progress.current(query)?.clone();
    let mut after = before.clone();
    remove_from_combat(&mut after, target);
    if before == after {
        return None;
    }
    progress.combat = Some(after.clone());
    Some(MagicEventKind::CombatChanged {
        game: query.address().game,
        flow,
        before: Some(vizier_core::Shared::new(before)),
        after: Some(vizier_core::Shared::new(after)),
    })
}

pub(super) use crate::state::remove_from_combat;
