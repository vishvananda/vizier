//! CR 702.164: combat damage to a player also gives the source's total toxic value.
use std::collections::{BTreeMap, BTreeSet};

use super::{CharacteristicRules, EngineFault};
use crate::CardPack;
use crate::state::{
    DamageEvent, DamageRecipient, GameInt, MagicEventKind, MagicState, ObjectReference,
};
use vizier_content_magic::{AbilityDefinition, StaticOperation, decode_static_operations};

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
        let amount = source_toxic_value(&query, pack, &assignment.source)?;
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

/// The total toxic value of one object (rule 702.164b). Each grant of one
/// toxic ability adds its value.
fn source_toxic_value(
    query: &super::query::RulesQuery<'_>,
    pack: &CardPack,
    source: &ObjectReference,
) -> Result<GameInt, EngineFault> {
    match source {
        ObjectReference::Live(object) => {
            let current = query
                .current_characteristics_shared(*object)
                .map_err(|_| EngineFault::Characteristics)?;
            let abilities = query
                .ability_instances(*object, &current.abilities, |ability| {
                    toxic_amount(pack, ability) > 0
                })
                .map_err(|_| EngineFault::Characteristics)?;
            toxic_value(pack, abilities)
        }
        ObjectReference::LastKnown(known) => {
            let abilities = &query
                .last_known(*known)
                .ok_or(EngineFault::Characteristics)?
                .characteristics
                .abilities;
            toxic_value(
                pack,
                abilities
                    .iter()
                    .filter_map(|id| pack.catalog().ability(*id)),
            )
        }
    }
}

/// The total toxic value that a value of an effect reads.
pub(super) fn object_toxic_value(
    query: &super::query::RulesQuery<'_>,
    object: &ObjectReference,
) -> Option<i64> {
    source_toxic_value(query, query.pack, object)
        .ok()
        .map(GameInt::get)
}

fn toxic_value<'a>(
    pack: &CardPack,
    abilities: impl IntoIterator<Item = &'a AbilityDefinition>,
) -> Result<GameInt, EngineFault> {
    let mut total = GameInt::ZERO;
    for ability in abilities {
        total = total
            .checked_add(toxic_amount(pack, ability).into())
            .map_err(|_| EngineFault::ProgramEvaluation)?;
    }
    Ok(total)
}

pub(super) fn toxic_amount(pack: &CardPack, ability: &AbilityDefinition) -> i64 {
    ability
        .programs
        .continuous
        .iter()
        .filter_map(|program| pack.catalog().program(*program))
        .filter_map(|program| decode_static_operations(program).ok())
        .flatten()
        .filter_map(|operation| {
            if let StaticOperation::Toxic { amount } = operation {
                Some(i64::from(amount))
            } else {
                None
            }
        })
        .sum()
}
