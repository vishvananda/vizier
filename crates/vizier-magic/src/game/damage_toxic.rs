//! CR 702.164: combat damage to a player also gives the source's total toxic value.
use std::collections::{BTreeMap, BTreeSet};

use super::{CharacteristicRules, EngineFault};
use crate::CardPack;
use crate::state::{
    DamageEvent, DamageRecipient, GameInt, MagicEventKind, MagicState, ObjectReference,
};
use vizier_content_magic::{AbilityDefId, StaticOperation, decode_static_operations};

pub(super) fn counter_events(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    damage: &DamageEvent,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = super::query::RulesQuery::new(state, pack, rules);
    let mut totals = BTreeMap::new();
    for assignment in &damage.assignments {
        if !assignment.combat {
            continue;
        }
        let abilities = match &assignment.source {
            ObjectReference::Live(object) => query
                .current_characteristics_shared(*object)
                .map_err(|_| EngineFault::Characteristics)?
                .abilities
                .clone(),
            ObjectReference::LastKnown(known) => query
                .last_known(*known)
                .ok_or(EngineFault::Characteristics)?
                .characteristics
                .abilities
                .clone(),
        };
        let amount = toxic_value(pack, &abilities)?;
        if amount == GameInt::ZERO {
            continue;
        }
        // Each player damaged by this source gets the total value once, irrespective of damage.
        let players = assignment
            .recipients
            .iter()
            .filter_map(|recipient| match recipient {
                DamageRecipient::Player {
                    game,
                    player,
                    amount,
                } if *amount > GameInt::ZERO => Some((*game, *player)),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        for recipient in players {
            let total = totals.entry(recipient).or_insert(GameInt::ZERO);
            *total = total
                .checked_add(amount)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
    }
    totals
        .into_iter()
        .map(|((game, player), amount)| {
            let context = state
                .active_or_enclosing_flow(game)
                .ok_or(EngineFault::ProgramEvaluation)?;
            let scoped = super::query::RulesQuery::for_flow(state, context.address(), pack, rules)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            let before = scoped
                .player(player)
                .ok_or(EngineFault::ProgramEvaluation)?
                .counters
                .get(&super::counter_kind::POISON_COUNTER)
                .copied()
                .unwrap_or(GameInt::ZERO);
            let after = before
                .checked_add(amount)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            Ok(MagicEventKind::PlayerCounterChanged {
                game,
                player,
                kind: super::counter_kind::POISON_COUNTER,
                before,
                after,
            })
        })
        .collect()
}

fn toxic_value(pack: &CardPack, abilities: &[AbilityDefId]) -> Result<GameInt, EngineFault> {
    let mut total = GameInt::ZERO;
    for ability in abilities
        .iter()
        .filter_map(|id| pack.catalog().ability(*id))
    {
        for program in &ability.programs.continuous {
            let Some(program) = pack.catalog().program(*program) else {
                continue;
            };
            let Ok(operations) = decode_static_operations(program) else {
                continue;
            };
            for operation in operations {
                if let StaticOperation::Toxic { amount } = operation {
                    total = total
                        .checked_add(i64::from(amount).into())
                        .map_err(|_| EngineFault::ProgramEvaluation)?;
                }
            }
        }
    }
    Ok(total)
}
