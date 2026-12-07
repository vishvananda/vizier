//! Attack observations for Auras attached to players.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use crate::game::{EngineFault, MagicEngine, triggers::ObservedTrigger};
use crate::state::{AttackerAssignment, ObjectReference, TypedValue};
use vizier_content_magic::{TriggerCapture, TriggerControllerScope, TriggerSubject};
use vizier_core::{EventSeq, ObjectId, PlayerId};

type Declaration<'a> = (&'a [ObjectId], PlayerId, &'a [AttackerAssignment]);

pub(super) fn handles(subject: TriggerSubject) -> bool {
    matches!(
        subject,
        TriggerSubject::AttacksAttachedPlayer
            | TriggerSubject::AttacksAttachedOrSourcePlayer
            | TriggerSubject::PlayerAttacksSourceController
    )
}

pub(super) fn observe(
    engine: &MagicEngine,
    ability: &vizier_content_magic::AbilityDefinition,
    source: ObjectId,
    controller: PlayerId,
    caused_by: EventSeq,
    (attackers, default_defender, assignments): Declaration<'_>,
) -> Result<Vec<ObservedTrigger>, EngineFault> {
    let trigger = ability.trigger.as_ref().ok_or(EngineFault::TriggerPlayer)?;
    if trigger.controller_scope != TriggerControllerScope::Any {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    let Some(attached_player) = engine.rules_query().attached_player(source) else {
        return Ok(Vec::new());
    };
    let source_reference = ObjectReference::Live(source);
    if trigger.subject == TriggerSubject::AttacksAttachedPlayer {
        if trigger.captures != [TriggerCapture::DefendingPlayer] {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
        let attacked = attackers.iter().any(|attacker| {
            engine.controller(*attacker) == Some(controller)
                && directly_attacks(*attacker, attached_player, default_defender, assignments)
        });
        return Ok(if attacked {
            vec![ObservedTrigger {
                address: engine.state.active_flow_address(),
                ability: ability.clone(),
                source: source_reference,
                controller,
                caused_by,
                captured: vec![TypedValue::Player(attached_player)],
            }]
        } else {
            Vec::new()
        });
    }
    if trigger.subject == TriggerSubject::AttacksAttachedOrSourcePlayer {
        if !trigger.captures.is_empty() {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
        let attacked_either_way = attackers.iter().any(|attacker| {
            let attacker_controller = engine.controller(*attacker);
            let defender = defender(*attacker, default_defender, assignments);
            (attacker_controller == Some(controller) && defender == attached_player)
                || (attacker_controller == Some(attached_player) && defender == controller)
        });
        return Ok(if attacked_either_way {
            vec![ObservedTrigger {
                address: engine.state.active_flow_address(),
                ability: ability.clone(),
                source: source_reference,
                controller,
                caused_by,
                captured: Vec::new(),
            }]
        } else {
            Vec::new()
        });
    }
    if trigger.subject == TriggerSubject::PlayerAttacksSourceController {
        if trigger.captures != [TriggerCapture::AttackingPlayer] {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
        let attacking_players = attackers
            .iter()
            .filter(|attacker| {
                directly_attacks(**attacker, controller, default_defender, assignments)
            })
            .filter_map(|attacker| engine.controller(*attacker))
            .filter(|attacker_controller| *attacker_controller != controller)
            .collect::<BTreeSet<_>>();
        return Ok(attacking_players
            .into_iter()
            .map(|attacking_player| ObservedTrigger {
                address: engine.state.active_flow_address(),
                ability: ability.clone(),
                source: source_reference.clone(),
                controller,
                caused_by,
                captured: vec![TypedValue::Player(attacking_player)],
            })
            .collect());
    }
    Err(EngineFault::TriggerConditionProgramUnhandled)
}

fn defender(
    attacker: ObjectId,
    default_defender: PlayerId,
    assignments: &[AttackerAssignment],
) -> PlayerId {
    assignments
        .iter()
        .find(|assignment| assignment.attacker == attacker)
        .map_or(default_defender, |assignment| assignment.defending_player)
}

fn directly_attacks(
    attacker: ObjectId,
    player: PlayerId,
    default_defender: PlayerId,
    assignments: &[AttackerAssignment],
) -> bool {
    assignments
        .iter()
        .find(|assignment| assignment.attacker == attacker)
        .map_or(default_defender == player, |assignment| {
            assignment.declared_defender == crate::state::DefenderRef::Player(player)
        })
}
