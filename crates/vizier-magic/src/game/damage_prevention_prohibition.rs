//! "Damage can't be prevented this turn" (rules 611.2a and 615.12). The effect
//! names no object and no player and lasts until the cleanup step of this turn.
//! While it holds, no prevention effect prevents damage. A redirection and a
//! change of the amount still apply, and so does the rest of what a prevention
//! effect does, such as the removal of a shield counter.
//!
//! "The damage can't be prevented" on a spell is a rule about the damage of
//! that spell alone, for as long as it is on the stack. The effect names its
//! source; damage of another source can still be prevented.
//!
//! A permanent states the same rule with a static ability: about all damage, or
//! about the damage that it, or each permanent of a set, deals. Such a rule
//! can name combat damage alone.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::EngineFault;
use super::evaluator::ProgramEffect;
use super::query::RulesQuery;
use crate::state::{
    DAMAGE_CANT_BE_PREVENTED, DamageEvent, Duration, EffectId, EffectKind, EffectState,
    MagicEventKind, ObjectReference, ObjectRole, RuleQueryEffect, RuleQueryKind, RulesSource,
    SOURCE_DAMAGE_CANT_BE_PREVENTED, TurnIdRef,
};
use std::borrow::Cow;
use vizier_content_magic::{ProgramId, StaticRestriction};
use vizier_core::PlayerId;
use vizier_rules::ProhibitedAct;

/// Whether damage of `source` can't be prevented now: no damage can, or the
/// source says so of its own damage, or a static rule says so.
///
/// Work: one pass over the effects of the game. A release with a static rule
/// also reads the live rules and the rules of the source.
pub(super) fn holds_for(query: &RulesQuery<'_>, source: &ObjectReference, combat: bool) -> bool {
    static_rule_holds(query, source, combat) || effect_holds(query, source)
}

/// Whether a static ability forbids the prevention. A rule that can't be read
/// forbids nothing. The rules of a source that left the battlefield are not
/// read.
fn static_rule_holds(query: &RulesQuery<'_>, source: &ObjectReference, combat: bool) -> bool {
    if !query.pack.forbids_damage_prevention() {
        return false;
    }
    let rule = |combat_only, of_recipient| StaticRestriction::Prohibition {
        act: ProhibitedAct::DamageUnpreventable {
            combat_only,
            of_recipient,
        },
        predicate: None,
        words: Vec::new(),
    };
    // A rule about combat damage alone says nothing about other damage.
    let scopes: &[bool] = if combat { &[false, true] } else { &[false] };
    if scopes.iter().any(|combat_only| {
        query
            .has_live_static_restriction(&rule(*combat_only, false))
            .unwrap_or(false)
    }) {
        return true;
    }
    let Some(dealer) = query.reference_object(source) else {
        return false;
    };
    matches!(source, ObjectReference::Live(_))
        && matches!(dealer.role, ObjectRole::Permanent(_))
        && query
            .contributed_restrictions(dealer.id)
            .is_ok_and(|rules| {
                scopes
                    .iter()
                    .any(|combat_only| rules.contains(&rule(*combat_only, true)))
            })
}

fn effect_holds(query: &RulesQuery<'_>, source: &ObjectReference) -> bool {
    if query.magic_state().effects().is_empty() {
        return false;
    }
    let dealer = query.reference_object(source).map(|object| object.id);
    query.effects().any(|(_, effect)| {
        let EffectKind::Query(rule) = &effect.kind else {
            return false;
        };
        let own = || {
            matches!(&effect.source, RulesSource::Object(made)
                if dealer.is_some()
                    && query.reference_object(made).map(|object| object.id) == dealer)
        };
        rule.kind == RuleQueryKind::Restriction
            && (rule.query == DAMAGE_CANT_BE_PREVENTED
                || rule.query == SOURCE_DAMAGE_CANT_BE_PREVENTED && own())
            && query.duration_active(&effect.duration)
    })
}

/// The part of `damage` that can be prevented.
///
/// Work: one pass over the effects of the game for each assignment.
pub(super) fn preventable<'a>(
    query: &RulesQuery<'_>,
    damage: &'a DamageEvent,
) -> Cow<'a, DamageEvent> {
    if !damage
        .assignments
        .iter()
        .any(|assignment| holds_for(query, &assignment.source, assignment.combat))
    {
        return Cow::Borrowed(damage);
    }
    let mut damage = damage.clone();
    damage
        .assignments
        .retain(|assignment| !holds_for(query, &assignment.source, assignment.combat));
    Cow::Owned(damage)
}

/// Run a prevention on the damage that can be prevented. The other
/// assignments stay as they are, in their places.
pub(super) fn around<T>(
    query: &RulesQuery<'_>,
    damage: &mut DamageEvent,
    prevent: impl FnOnce(&mut DamageEvent) -> Result<T, EngineFault>,
) -> Result<T, EngineFault> {
    let mut kept = Vec::new();
    let mut open = Vec::with_capacity(damage.assignments.len());
    for (index, assignment) in std::mem::take(&mut damage.assignments)
        .into_iter()
        .enumerate()
    {
        if holds_for(query, &assignment.source, assignment.combat) {
            kept.push((index, assignment));
        } else {
            open.push(assignment);
        }
    }
    damage.assignments = open;
    let result = prevent(damage);
    for (index, assignment) in kept {
        let index = index.min(damage.assignments.len());
        damage.assignments.insert(index, assignment);
    }
    result
}

pub(super) fn event(
    query: RulesQuery<'_>,
    id: EffectId,
    source: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
) -> MagicEventKind {
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: query.address().game,
        flow: Some(query.active_flow_id()),
        source: RulesSource::Object(source.clone()),
        controller: Some(controller),
        created_at: query.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: query.address().game,
            flow: query.active_flow_id(),
            turn: query.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: DAMAGE_CANT_BE_PREVENTED,
            predicate: None,
            priority: 0,
        }),
        captured: Vec::new(),
    }))
}

/// Plan the effect of a resolving spell. `false` is another effect.
pub(super) fn plan_spell<'a>(
    query: impl Into<RulesQuery<'a>>,
    spell_object: vizier_core::ObjectId,
    spell: &crate::state::SpellState,
    effect: &ProgramEffect,
    plan: &mut super::resolve::SpellResolutionPlan,
) -> Result<bool, EngineFault> {
    let ProgramEffect::ForbidDamagePrevention { own_damage } = effect else {
        return Ok(false);
    };
    let id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    let source = ObjectReference::Live(spell_object);
    let mut created = event(query.into(), id, &source, spell.controller, spell.program);
    if *own_damage && let MagicEventKind::EffectCreated(state) = &mut created {
        state.duration = Duration::WhileSource(source);
        if let EffectKind::Query(rule) = &mut state.kind {
            rule.query = SOURCE_DAMAGE_CANT_BE_PREVENTED;
        }
    }
    plan.mutations.push(created);
    Ok(true)
}
