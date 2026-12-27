//! CR 120.4c changes the results of damage after prevention and redirection.

use std::collections::BTreeMap;

use vizier_content_magic::{StaticDamageOutcome, StaticDamageSource, StaticRestriction};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::{EngineFault, query::RulesQuery};
use crate::state::{DamageEvent, DamageLifeLoss, DamageRecipient, ObjectReference};

struct LifeFloor {
    source: ObjectId,
    damage_source: StaticDamageSource,
    minimum: i64,
}

pub(super) fn record(
    query: RulesQuery<'_>,
    damage: &mut DamageEvent,
    gains: &[(PlayerId, vizier_core::CheckedI64)],
) -> Result<(), EngineFault> {
    if !damage.results.is_empty() {
        return Err(EngineFault::Proposal);
    }
    let game = query.address().game;
    let mut losses = BTreeMap::<PlayerId, Vec<(&ObjectReference, i64)>>::new();
    for assignment in &damage.assignments {
        if assignment
            .infect
            .as_ref()
            .is_some_and(|infect| !infect.creatures_only)
        {
            continue;
        }
        for recipient in &assignment.recipients {
            if let DamageRecipient::Player {
                game: target_game,
                player,
                amount,
            } = recipient
                && *target_game == game
            {
                if *amount <= CheckedI64::ZERO {
                    return Err(EngineFault::Proposal);
                }
                losses
                    .entry(*player)
                    .or_default()
                    .push((&assignment.source, amount.get()));
            }
        }
    }
    if losses.is_empty() {
        return Ok(());
    }
    let mut floors = BTreeMap::<PlayerId, Vec<LifeFloor>>::new();
    for entry in query.live_static_restrictions()?.iter() {
        if let StaticRestriction::DamageInterception {
            source: ref damage_source,
            recipient: vizier_content_magic::StaticDamageRecipient::Controller,
            condition: vizier_content_magic::StaticDamageCondition::Always,
            outcome: StaticDamageOutcome::ControllerLifeFloor { minimum },
        } = entry.restriction
            // A rule that a resolution made names its player.
            && let Some(controller) =
                entry.fixed_player.or_else(|| query.controller(entry.source))
            && losses.contains_key(&controller)
        {
            floors.entry(controller).or_default().push(LifeFloor {
                source: entry.source,
                damage_source: damage_source.clone(),
                minimum,
            });
        }
    }
    let raw_totals: BTreeMap<PlayerId, i128> = losses
        .iter()
        .map(|(player, losses)| (*player, total_loss(losses)))
        .collect();
    // A rule that changes the loss applies before a life floor: the player
    // who loses the life chooses that order (rule 616.1), and the floor
    // then keeps more life.
    if query.pack.has_count_rules() {
        for (player, losses) in &mut losses {
            for (_, loss) in losses.iter_mut() {
                *loss = super::counted_replacement::life_lost(query, *player, *loss)?;
            }
        }
    }
    let mut kept = Vec::new();
    for player in losses.keys() {
        // A player who cannot lose life takes the damage and loses nothing
        // (rule 119.8), also where the life total cannot change.
        if super::life_gain_prohibition::payment_locked(query, *player)
            || super::loss::has_restriction(
                query,
                *player,
                &StaticRestriction::ControllerDamageKeepsLife,
            )?
        {
            kept.push(*player);
        }
    }
    for (player, losses) in &mut losses {
        if kept.contains(player) {
            damage.results.push(DamageLifeLoss {
                game,
                player: *player,
                amount: CheckedI64::ZERO,
            });
            continue;
        }
        let player = *player;
        let unchanged = raw_totals.get(&player).copied().unwrap_or(0);
        let mut floors = floors.remove(&player).unwrap_or_default();
        if floors.is_empty() && total_loss(losses) == unchanged {
            continue;
        }
        let before = query
            .player(player)
            .ok_or(EngineFault::TriggerPlayer)?
            .life
            .get();
        let simultaneous_gain = simultaneous_gain(query, gains, player)?;
        // Multiple source-independent floors reduce to the highest applicable threshold.
        floors.sort_by_key(|floor| std::cmp::Reverse(floor.minimum));
        for floor in floors {
            if before < floor.minimum {
                continue;
            }
            let room = i128::from(before) - i128::from(floor.minimum) + simultaneous_gain;
            let mut excess = total_loss(losses) - room;
            for (source, loss) in losses.iter_mut() {
                if excess <= 0 {
                    break;
                }
                if !query.static_damage_source_matches(
                    source,
                    &floor.damage_source,
                    floor.source,
                )? {
                    continue;
                }
                let reduction = excess.min(i128::from(*loss));
                *loss -= i64::try_from(reduction).map_err(|_| EngineFault::LifeOverflow)?;
                excess -= reduction;
            }
        }
        let remaining = total_loss(losses);
        if remaining != unchanged {
            damage.results.push(DamageLifeLoss {
                game,
                player,
                amount: i64::try_from(remaining)
                    .map_err(|_| EngineFault::LifeOverflow)?
                    .into(),
            });
        }
    }
    Ok(())
}

fn total_loss(losses: &[(&ObjectReference, i64)]) -> i128 {
    losses.iter().map(|(_, loss)| i128::from(*loss)).sum()
}

fn simultaneous_gain(
    query: RulesQuery<'_>,
    gains: &[(PlayerId, CheckedI64)],
    player: PlayerId,
) -> Result<i128, EngineFault> {
    if !gains.iter().any(|(recipient, _)| *recipient == player)
        || !super::life_gain_prohibition::gain_allowed(query, player)?
        // A gain that a rule replaces gives no room.
        || super::life_replacement::others_outcome(query, player)?.is_some()
    {
        return Ok(0);
    }
    gains
        .iter()
        .filter(|(recipient, _)| *recipient == player)
        .try_fold(0, |total, (_, amount)| {
            let gain = super::life_gain_increase::amount(query, player, amount.get())?;
            Ok(total + i128::from(gain))
        })
}
