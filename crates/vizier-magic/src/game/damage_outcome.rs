//! Capture damage result facts at the proposal boundary, not at a later query.

use super::{EngineFault, MagicEngine};
use crate::state::{
    DamageEvent, DamageOutcome, DamageRecipient, DamageRecipientOutcome, LOYALTY_COUNTER,
    MagicEventKind, TargetRef,
};
use vizier_core::{CheckedI64, PlayerId};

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
    Ok(result)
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
            if engine.pack.planeswalker_type().is_some_and(|planeswalker| {
                characteristics.type_line.card_types.contains(&planeswalker)
            }) {
                let loyalty = mutations.iter().rev().find_map(|mutation| match mutation {
                    MagicEventKind::ObjectCounterChanged {
                        object: affected,
                        kind: LOYALTY_COUNTER,
                        after,
                        ..
                    } if affected == object => Some(*after),
                    _ => None,
                });
                return Ok(loyalty
                    .or_else(|| state.counters.get(&LOYALTY_COUNTER).copied())
                    .map_or(0, CheckedI64::get));
            }
            Ok(characteristics.toughness.map_or(0, CheckedI64::get))
        }
        TargetRef::Team(_) => Err(EngineFault::UnsupportedTeamTarget),
    }
}
