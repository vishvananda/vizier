//! Record the packet each applied prevention effect actually reduced.
use std::collections::BTreeMap;

use crate::DamageAffected;
use crate::game::EngineFault;
use crate::state::{
    DamageEvent, DamageInterception, DamagePrevention, DamageRecipient, GameInt, ObjectReference,
    PreventedDamageReceipt, RulesSource,
};

use super::RulesQuery;

type Pair = (ObjectReference, DamageAffected);
type Totals = BTreeMap<Pair, (usize, DamageRecipient)>;

pub(super) fn capture(damage: &DamageEvent) -> Result<Totals, EngineFault> {
    let mut totals = Totals::new();
    for assignment in &damage.assignments {
        for &recipient in &assignment.recipients {
            let affected = match recipient {
                DamageRecipient::Player { player, .. } => DamageAffected::Player(player),
                DamageRecipient::Object { object, .. } => DamageAffected::Object(object),
            };
            let n = totals.len();
            let (_, total) = totals
                .entry((assignment.source.clone(), affected))
                .or_insert((n, with_amount(recipient, GameInt::ZERO)));
            let sum = amount(*total)
                .checked_add(amount(recipient))
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            *total = with_amount(recipient, sum);
        }
    }
    Ok(totals)
}

pub(super) fn append(
    query: &RulesQuery<'_>,
    damage: &mut DamageEvent,
    interception: DamageInterception,
    before: Totals,
) -> Result<(), EngineFault> {
    let after = capture(damage)?;
    let by = match interception {
        DamageInterception::StaticAbility { source, .. }
        | DamageInterception::StaticAbilityForOccurrence { source, .. }
        | DamageInterception::StaticAbilityForAffected { source, .. } => {
            Some(ObjectReference::Live(source))
        }
        DamageInterception::CounterBacked { object, .. }
        | DamageInterception::ShieldCounter { object } => Some(ObjectReference::Live(object)),
        DamageInterception::Effect(effect)
        | DamageInterception::EffectForObject { effect, .. }
        | DamageInterception::EffectPart { effect, .. } => {
            query
                .effect(effect)
                .and_then(|effect| match &effect.source {
                    RulesSource::Object(source) => Some(source.clone()),
                    RulesSource::Ability(_) | RulesSource::Rule(_) | RulesSource::Format(_) => None,
                })
        }
        DamageInterception::DeclineForObject { .. } => return Ok(()),
    };
    let mut ordered = before.into_iter().collect::<Vec<_>>();
    ordered.sort_by_key(|(_, (order, _))| *order);
    for ((source, affected), (_, recipient)) in ordered {
        let remaining = after
            .get(&(source.clone(), affected))
            .map_or(GameInt::ZERO, |(_, after)| amount(*after));
        let prevented = amount(recipient)
            .checked_sub(remaining)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if prevented > GameInt::ZERO {
            damage.prevention.push(DamagePrevention::Receipt(Box::new(
                PreventedDamageReceipt {
                    source,
                    recipient: with_amount(recipient, prevented),
                    by: by.clone(),
                },
            )));
        }
    }
    Ok(())
}

fn with_amount(recipient: DamageRecipient, amount: GameInt) -> DamageRecipient {
    match recipient {
        DamageRecipient::Player { game, player, .. } => DamageRecipient::Player {
            game,
            player,
            amount,
        },
        DamageRecipient::Object { object, .. } => DamageRecipient::Object { object, amount },
    }
}

fn amount(recipient: DamageRecipient) -> GameInt {
    match recipient {
        DamageRecipient::Player { amount, .. } | DamageRecipient::Object { amount, .. } => amount,
    }
}
