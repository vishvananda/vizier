//! Capture damage result facts at the proposal boundary, not at a later query.

use super::{EngineFault, MagicEngine};
use crate::game::query::RulesQuery;
use crate::state::{
    DEFENSE_COUNTER, DamageEvent, DamageOutcome, DamageRecipient, DamageRecipientOutcome,
    LOYALTY_COUNTER, MagicEventKind, ObjectRole, TargetRef,
};
use std::collections::BTreeMap;
use vizier_content_magic::CardTypeId;
use vizier_core::{CheckedI64, ObjectId, PlayerId};

pub(super) fn observe(
    engine: &MagicEngine,
    targets: &[(TargetRef, i64)],
    damage: Option<&DamageEvent>,
    mutations: &[MagicEventKind],
) -> Result<DamageOutcome, EngineFault> {
    let mut result = DamageOutcome {
        total: 0,
        recipients: Vec::new(),
    };
    for (target, _) in targets {
        include_recipient(engine, &mut result, target.clone(), 0, mutations)?;
    }
    for recipient in damage
        .into_iter()
        .flat_map(|damage| &damage.assignments)
        .flat_map(|assignment| &assignment.recipients)
    {
        let (target, amount) = match recipient {
            DamageRecipient::Player { player, amount, .. } => {
                (TargetRef::Player(*player), amount.get())
            }
            DamageRecipient::Object { object, amount } => {
                (TargetRef::Object(*object), amount.get())
            }
        };
        include_recipient(engine, &mut result, target, amount, mutations)?;
        result.total = result
            .total
            .checked_add(amount)
            .ok_or(EngineFault::ProgramEvaluation)?;
    }
    let query = engine.rules_query();
    for recipient in &mut result.recipients {
        if let TargetRef::Object(object) = recipient.target {
            recipient.excess = excess(query, object, recipient.amount, recipient.bound, damage)?;
        }
    }
    Ok(result)
}

/// The excess damage that the event deals to each damaged permanent. `query`
/// reads the state before the damage; a watch of excess damage takes this,
/// because the event itself does not keep it. Work is one pass of the
/// recipients and one read of each damaged permanent.
pub(super) fn excess_by_object(
    query: RulesQuery<'_>,
    damage: &DamageEvent,
) -> Result<BTreeMap<ObjectId, i64>, EngineFault> {
    let mut totals = BTreeMap::new();
    for recipient in damage
        .assignments
        .iter()
        .flat_map(|assignment| &assignment.recipients)
    {
        let DamageRecipient::Object { object, amount } = recipient else {
            continue;
        };
        let total: &mut i64 = totals.entry(*object).or_default();
        *total = total
            .checked_add(amount.get())
            .ok_or(EngineFault::ProgramEvaluation)?;
    }
    for (object, total) in &mut totals {
        let loyalty = query
            .object(*object)
            .and_then(|state| state.counters.get(&LOYALTY_COUNTER).copied())
            .map_or(0, CheckedI64::get);
        *total = excess(query, *object, *total, loyalty, Some(damage))?;
    }
    Ok(totals)
}

/// Rule 120.10, from the state before the damage. Lethal damage counts the
/// damage that is marked and deathtouch (rule 702.2c). `bound` is the loyalty
/// of a planeswalker before the damage.
fn excess(
    query: RulesQuery<'_>,
    object: ObjectId,
    amount: i64,
    bound: i64,
    damage: Option<&DamageEvent>,
) -> Result<i64, EngineFault> {
    let Some(permanent) = query.object(object).and_then(|state| match &state.role {
        ObjectRole::Permanent(permanent) => Some(permanent),
        _ => None,
    }) else {
        return Ok(0);
    };
    let characteristics = query
        .current_characteristics(object)
        .map_err(|_| EngineFault::Characteristics)?;
    let is = |card_type: Option<CardTypeId>| {
        card_type.is_some_and(|card_type| characteristics.type_line.card_types.contains(&card_type))
    };
    let mut excess = 0;
    if is(query.pack.planeswalker_type()) {
        excess = amount.saturating_sub(bound).max(0);
    }
    if super::battle::is_battle(query.pack, &characteristics.type_line) {
        let defense = query
            .object(object)
            .and_then(|state| state.counters.get(&DEFENSE_COUNTER).copied())
            .map_or(0, CheckedI64::get);
        excess = excess.max(amount.saturating_sub(defense).max(0));
    }
    if is(query.pack.creature_type())
        && let Some(toughness) = characteristics.toughness
    {
        let deathtouch = damage.into_iter().flat_map(|damage| &damage.assignments).any(
            |assignment| {
                assignment.deathtouch
                    && assignment.recipients.iter().any(|recipient| {
                        matches!(recipient, DamageRecipient::Object { object: hit, .. } if *hit == object)
                    })
            },
        );
        let threshold = query
            .lethal_damage_threshold(object, characteristics.power, Some(toughness))?
            .ok_or(EngineFault::Characteristics)?;
        let mut lethal = if permanent.damage.deathtouch_sources.is_empty() {
            threshold
                .get()
                .saturating_sub(permanent.damage.marked.get())
                .max(0)
        } else {
            0
        };
        if deathtouch {
            lethal = lethal.min(1);
        }
        excess = excess.max(amount.saturating_sub(lethal).max(0));
    }
    Ok(excess)
}

fn include_recipient(
    engine: &MagicEngine,
    result: &mut DamageOutcome,
    target: TargetRef,
    amount: i64,
    mutations: &[MagicEventKind],
) -> Result<(), EngineFault> {
    if let Some(recipient) = result
        .recipients
        .iter_mut()
        .find(|recipient| recipient.target == target)
    {
        recipient.amount = recipient
            .amount
            .checked_add(amount)
            .ok_or(EngineFault::ProgramEvaluation)?;
    } else {
        result.recipients.push(DamageRecipientOutcome {
            bound: recipient_bound(engine, &target, mutations)?,
            target,
            amount,
            excess: 0,
        });
    }
    Ok(())
}

pub(super) fn life_before_damage(
    engine: &MagicEngine,
    player: PlayerId,
    mutations: &[MagicEventKind],
) -> Result<CheckedI64, EngineFault> {
    let mut life = engine
        .player(player)
        .map(|state| state.life)
        .ok_or(EngineFault::SpellController)?;
    for mutation in mutations {
        if let MagicEventKind::LifeChanged {
            player: affected,
            after,
            ..
        } = mutation
            && *affected == player
        {
            life = *after;
        }
    }
    Ok(life)
}

pub(super) fn recipient_bound(
    engine: &MagicEngine,
    target: &TargetRef,
    mutations: &[MagicEventKind],
) -> Result<i64, EngineFault> {
    match target {
        TargetRef::Player(player) => Ok(life_before_damage(engine, *player, mutations)?.get()),
        TargetRef::Object(object) => {
            let Some(state) = engine.rules_query().object(*object) else {
                return Ok(0);
            };
            let characteristics = engine
                .current_characteristics(*object)
                .map_err(|_| EngineFault::Characteristics)?;
            let kind = if engine.pack.planeswalker_type().is_some_and(|planeswalker| {
                characteristics.type_line.card_types.contains(&planeswalker)
            }) {
                Some(LOYALTY_COUNTER)
            } else {
                super::battle::is_battle(&engine.pack, &characteristics.type_line)
                    .then_some(DEFENSE_COUNTER)
            };
            if let Some(kind) = kind {
                let changed = mutations.iter().rev().find_map(|mutation| match mutation {
                    MagicEventKind::ObjectCounterChanged {
                        object: affected,
                        kind: of,
                        after,
                        ..
                    } if affected == object && *of == kind => Some(*after),
                    _ => None,
                });
                return Ok(changed
                    .or_else(|| state.counters.get(&kind).copied())
                    .map_or(0, CheckedI64::get));
            }
            Ok(characteristics.toughness.map_or(0, CheckedI64::get))
        }
        TargetRef::Team(_) => Err(EngineFault::UnsupportedTeamTarget),
    }
}
