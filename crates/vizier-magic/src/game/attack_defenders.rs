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
        DefenderRef::Planeswalker(ObjectReference::LastKnown(_)) | DefenderRef::Battle(_) => None,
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
        if !declared.contains(&choice.attacker)
            || defenders
                .insert(choice.attacker, choice.defender.clone())
                .is_some()
            || defending_player(engine, player, &choice.defender).is_none()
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
        DefenderRef::Planeswalker(ObjectReference::LastKnown(_)) | DefenderRef::Battle(_) => {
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
    }
    choices
}
