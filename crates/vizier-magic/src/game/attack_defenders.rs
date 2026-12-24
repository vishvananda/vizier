//! The defender chosen for each declared attacker, including planeswalkers.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{AttackBand, CommandRejection, MagicEngine};
use crate::state::{BandId, DefenderRef, ObjectReference, ObjectRole};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttackerDefender {
    pub attacker: ObjectId,
    pub defender: DefenderRef,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibleDefender {
    Player(PlayerId),
    Planeswalker(u64),
    Battle(u64),
}

pub(super) fn project(
    defender: &DefenderRef,
    projection: &mut super::ViewerProjection,
) -> Option<VisibleDefender> {
    match defender {
        DefenderRef::Player(player) => Some(VisibleDefender::Player(*player)),
        DefenderRef::Planeswalker(ObjectReference::Live(object)) => {
            Some(VisibleDefender::Planeswalker(projection.handle(*object)))
        }
        DefenderRef::Battle(ObjectReference::Live(object)) => {
            Some(VisibleDefender::Battle(projection.handle(*object)))
        }
        DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
        | DefenderRef::Battle(ObjectReference::LastKnown(_)) => None,
    }
}

pub(super) struct AttackPlan {
    pub bands: BTreeMap<ObjectId, BandId>,
    pub defenders: BTreeMap<ObjectId, DefenderRef>,
}

pub(super) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    attackers: &[ObjectId],
    default: PlayerId,
    choices: &[AttackerDefender],
    bands: &[AttackBand],
) -> Result<AttackPlan, CommandRejection> {
    let mut defenders = BTreeMap::new();
    let declared = attackers.iter().copied().collect::<BTreeSet<_>>();
    for choice in choices {
        let defender = as_declared(engine, &choice.defender);
        if !declared.contains(&choice.attacker)
            || defending_player(engine, player, &defender).is_none()
            || defenders.insert(choice.attacker, defender).is_some()
        {
            return Err(CommandRejection::IllegalDefender);
        }
    }
    for attacker in attackers {
        defenders
            .entry(*attacker)
            .or_insert(DefenderRef::Player(default));
    }
    let band_ids = engine.validate_attack_bands(attackers, bands)?;
    for band in bands {
        let Some(first) = band
            .attackers
            .first()
            .and_then(|attacker| defenders.get(attacker))
        else {
            return Err(CommandRejection::IllegalAttacker);
        };
        if band
            .attackers
            .iter()
            .any(|attacker| defenders.get(attacker) != Some(first))
        {
            return Err(CommandRejection::IllegalAttacker);
        }
    }
    Ok(AttackPlan {
        bands: band_ids,
        defenders,
    })
}

/// The defender that attacking this permanent is: a permanent that is a
/// battle and no planeswalker is attacked as a battle (rule 506.4e keeps the
/// planeswalker of one that is both).
pub(super) fn permanent_defender(
    query: super::query::RulesQuery<'_>,
    object: ObjectId,
) -> DefenderRef {
    let battle = query
        .current_characteristics_shared(object)
        .is_ok_and(|current| {
            super::battle::is_battle(query.pack, &current.type_line)
                && !query
                    .pack
                    .planeswalker_type()
                    .is_some_and(|kind| current.type_line.card_types.contains(&kind))
        });
    if battle {
        DefenderRef::Battle(ObjectReference::Live(object))
    } else {
        DefenderRef::Planeswalker(ObjectReference::Live(object))
    }
}

/// A simulation names the attacked permanent without its kind.
fn as_declared(engine: &MagicEngine, defender: &DefenderRef) -> DefenderRef {
    if let DefenderRef::Planeswalker(ObjectReference::Live(object)) = defender {
        permanent_defender(engine.rules_query(), *object)
    } else {
        defender.clone()
    }
}

pub(super) fn defending_player(
    engine: &MagicEngine,
    attacker: PlayerId,
    defender: &DefenderRef,
) -> Option<PlayerId> {
    let player = match defender {
        DefenderRef::Player(player) => *player,
        DefenderRef::Planeswalker(ObjectReference::Live(object)) => {
            let state = engine.state.active_object(*object)?;
            let ObjectRole::Permanent(permanent) = &state.role else {
                return None;
            };
            if permanent.phased_out
                || !engine.pack.planeswalker_type().is_some_and(|kind| {
                    engine
                        .current_characteristics(*object)
                        .is_ok_and(|current| current.type_line.card_types.contains(&kind))
                })
            {
                return None;
            }
            engine.controller(*object)?
        }
        // A battle is attacked by a player whose defending player is its
        // protector, who can be its controller (rule 310.9b).
        DefenderRef::Battle(ObjectReference::Live(object)) => {
            let state = engine.state.active_object(*object)?;
            let ObjectRole::Permanent(permanent) = &state.role else {
                return None;
            };
            if permanent.phased_out {
                return None;
            }
            super::battle::protector(engine.rules_query(), *object)?
        }
        DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
        | DefenderRef::Battle(ObjectReference::LastKnown(_)) => {
            return None;
        }
    };
    engine
        .legal_defenders(attacker)
        .contains(&player)
        .then_some(player)
}

pub(super) fn choices(
    engine: &MagicEngine,
    player: PlayerId,
    defender: PlayerId,
) -> Vec<DefenderRef> {
    let mut choices = vec![DefenderRef::Player(defender)];
    for object in engine.objects_in(engine.location(crate::state::ZoneKind::Battlefield, None)) {
        let candidate = DefenderRef::Planeswalker(ObjectReference::Live(*object));
        if defending_player(engine, player, &candidate) == Some(defender) {
            choices.push(candidate);
        }
        let candidate = DefenderRef::Battle(ObjectReference::Live(*object));
        if defending_player(engine, player, &candidate) == Some(defender) {
            choices.push(candidate);
        }
    }
    choices
}
