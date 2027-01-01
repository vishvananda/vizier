//! Capture infect or wither on a damage source and its final creature recipients.

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{
    DEFENSE_COUNTER, DamageEvent, DamageExceptions, DamageRecipient, InfectDamage, LOYALTY_COUNTER,
    ObjectReference,
};
use std::collections::BTreeSet;
use vizier_content_magic::{
    CardTypeId, StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient,
    StaticDamageSource, StaticRestriction,
};
use vizier_core::PlayerId;

pub(super) fn mark(query: &RulesQuery<'_>, mut damage: DamageEvent) -> DamageEvent {
    let infect = query.pack.catalog().registries.keywords.id_for("Infect");
    let wither = query.pack.catalog().registries.keywords.id_for("Wither");
    if infect.is_none() && wither.is_none() {
        return damage;
    }
    for assignment in &mut damage.assignments {
        if assignment.infect.is_some() {
            continue;
        }
        let keywords = match assignment.source {
            ObjectReference::Live(object) => query
                .current_characteristics(object)
                .ok()
                .map(|current| current.keywords),
            ObjectReference::LastKnown(known) => query
                .last_known(known)
                .map(|known| known.characteristics.keywords.clone()),
        };
        let Some(keywords) = keywords else {
            continue;
        };
        let poisons = infect.is_some_and(|keyword| keywords.contains(&keyword));
        let withers = wither.is_some_and(|keyword| keywords.contains(&keyword));
        if poisons || withers {
            assignment.infect = Some(InfectDamage {
                creatures_only: !poisons,
                ..InfectDamage::default()
            });
        }
    }
    damage
}

/// Record what the final object recipients are as the damage is dealt: the
/// creatures that infect and wither give counters, and the permanents that
/// lack the type that one result of damage needs. One pass over recipients.
pub(super) fn capture_recipients(
    query: &RulesQuery<'_>,
    damage: &mut DamageEvent,
) -> Result<(), EngineFault> {
    // A guard sees the state before any damage in this event. Redirection
    // has already established which players are actually dealt damage.
    if query.pack.has_infect_recipients()
        && damage.assignments.iter().any(|assignment| {
            assignment
                .infect
                .as_ref()
                .is_none_or(|mark| mark.creatures_only)
                && assignment
                    .recipients
                    .iter()
                    .any(|to| matches!(to, DamageRecipient::Player { .. }))
        })
    {
        let mut affected = BTreeSet::new();
        for entry in query.live_static_restrictions()?.iter() {
            if let StaticRestriction::DamageInterception {
                source: StaticDamageSource::Any,
                recipient: StaticDamageRecipient::Controller,
                condition: StaticDamageCondition::Always,
                outcome: StaticDamageOutcome::AsInfect,
            } = entry.restriction
                && let Some(player) = entry
                    .fixed_player
                    .or_else(|| query.controller(entry.source))
            {
                affected.insert(player);
            }
        }
        if !affected.is_empty() {
            apply_to_players(damage, query.address().game, &affected);
        }
    }
    let creature = query
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature");
    let planeswalker = query.pack.planeswalker_type();
    for assignment in &mut damage.assignments {
        if let Some(infect) = &mut assignment.infect {
            infect.creatures.clear();
        }
        let mut exceptions = DamageExceptions::default();
        for recipient in &assignment.recipients {
            let DamageRecipient::Object { object, .. } = recipient else {
                continue;
            };
            let current = query
                .current_characteristics_shared(*object)
                .map_err(|_| EngineFault::Characteristics)?;
            let is = |card_type: Option<CardTypeId>| {
                card_type.is_some_and(|id| current.type_line.card_types.contains(&id))
            };
            let holds = |kind| {
                query
                    .object(*object)
                    .is_some_and(|state| state.counters.contains_key(&kind))
            };
            if is(creature) {
                if let Some(infect) = &mut assignment.infect {
                    infect.creatures.push(*object);
                }
            } else {
                exceptions.unmarked.push(*object);
            }
            if holds(LOYALTY_COUNTER) && !is(planeswalker) {
                exceptions.keeps_loyalty.push(*object);
            }
            if holds(DEFENSE_COUNTER) && !super::battle::is_battle(query.pack, &current.type_line) {
                exceptions.keeps_defense.push(*object);
            }
        }
        if let Some(infect) = &mut assignment.infect {
            infect.creatures.sort_unstable();
            infect.creatures.dedup();
        }
        for list in [
            &mut exceptions.keeps_loyalty,
            &mut exceptions.keeps_defense,
            &mut exceptions.unmarked,
        ] {
            list.sort_unstable();
            list.dedup();
        }
        assignment.exceptions = exceptions;
    }
    Ok(())
}

/// The infect flag belongs to an assignment, whereas an as-though rule can
/// apply to just one of its recipients. Keep the same simultaneous event,
/// sources, amounts and recipient order. Split only where the result differs.
/// Wither still applies to the creatures of the original assignment.
fn apply_to_players(
    damage: &mut DamageEvent,
    game: crate::state::GameInstanceId,
    players: &BTreeSet<PlayerId>,
) {
    let affected = |recipient: &DamageRecipient| {
        matches!(recipient, DamageRecipient::Player { game: at, player, .. }
            if *at == game && players.contains(player))
    };
    for mut assignment in std::mem::take(&mut damage.assignments) {
        if assignment
            .infect
            .as_ref()
            .is_some_and(|mark| !mark.creatures_only)
            || !assignment.recipients.iter().any(affected)
        {
            damage.assignments.push(assignment);
            continue;
        }
        if assignment.recipients.iter().all(affected) {
            assignment.infect = Some(InfectDamage::default());
            damage.assignments.push(assignment);
            continue;
        }
        let recipients = std::mem::take(&mut assignment.recipients);
        for group in recipients.chunk_by(|a, b| affected(a) == affected(b)) {
            let mut part = assignment.clone();
            part.recipients.extend_from_slice(group);
            if affected(&group[0]) {
                part.infect = Some(InfectDamage::default());
            }
            damage.assignments.push(part);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{DamageSourceAssignment, GameInstanceId, GameInt};
    use vizier_core::ObjectId;

    #[test]
    fn only_final_affected_players_take_damage_as_infect() {
        let game = GameInstanceId::from_index(0);
        let one = PlayerId(1);
        let two = PlayerId(2);
        let source = ObjectReference::Live(ObjectId::from_parts(0, 1));
        let player = |player| DamageRecipient::Player {
            game,
            player,
            amount: GameInt::new(2),
        };
        let recipients = vec![
            player(two),
            player(one),
            DamageRecipient::Object {
                object: ObjectId::from_parts(1, 1),
                amount: GameInt::new(1),
            },
        ];
        let wither = InfectDamage {
            creatures_only: true,
            ..InfectDamage::default()
        };
        for initial in [None, Some(wither), Some(InfectDamage::default())] {
            let mut damage = DamageEvent {
                assignments: vec![DamageSourceAssignment {
                    source: source.clone(),
                    combat: true,
                    deathtouch: true,
                    infect: initial.clone(),
                    recipients: recipients.clone(),
                    exceptions: DamageExceptions::default(),
                }],
                results: Vec::new(),
                prevention: Vec::new(),
            };
            let players = BTreeSet::from([one]);
            apply_to_players(&mut damage, game, &players);
            let after_first_application = damage.clone();
            apply_to_players(&mut damage, game, &players);
            assert_eq!(damage, after_first_application);
            let parts = &damage.assignments;
            assert!(
                parts
                    .iter()
                    .all(|p| p.source == source && p.combat && p.deathtouch)
            );
            assert!(parts.iter().flat_map(|p| &p.recipients).eq(&recipients));
            if initial.as_ref().is_some_and(|mark| !mark.creatures_only) {
                assert_eq!(parts.len(), 1);
                assert_eq!(parts[0].infect, initial);
            } else {
                assert_eq!(parts.len(), 3);
                assert_eq!(parts[0].infect, initial);
                assert_eq!(parts[1].infect, Some(InfectDamage::default()));
                assert_eq!(parts[2].infect, initial);
            }
        }
    }
}
