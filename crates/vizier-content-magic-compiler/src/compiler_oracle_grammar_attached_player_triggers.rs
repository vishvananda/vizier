//! Resolve player-Aura triggers with the players captured by their event.

use oracle_ir_grammar::model::ir;

use crate::compiler_triggers::attached_player_combat;

use super::super::{
    Lowered, aura::Host, qualified_aura_host::QualifiedHost, single_operation, unannounced,
};

use ir::{
    AttackDefenders, EventSpec,
    Expr::Constant,
    Instruction, ObjectFilter, ObjectRef, ObjectSet, Operation,
    PlayerRef::{AbilityController, EnchantedBy, EventOtherPlayer, EventSubject},
    PlayerSet::{All, One, Union},
    Recipients,
};

pub(super) fn lower(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    host: Option<Host>,
) -> Option<Lowered> {
    if !unannounced(announcement) || !matches!(host, Some(Host::Qualified(QualifiedHost::Opponent)))
    {
        return None;
    }
    if let EventSpec::Turn {
        point: ir::TurnPoint::EndStepBegins,
        players: One(EnchantedBy(attachment)),
    } = event
        && matches!(attachment.as_ref(), ObjectRef::Source)
        && matches!(single_operation(body)?, Operation::Draw { players: Union(players), amount: Constant(1) }
            if matches!(players.as_slice(), [One(AbilityController), One(EventSubject)]
                | [One(EventSubject), One(AbilityController)]))
    {
        return Some(attached_player_combat::end_step_draw());
    }
    if let EventSpec::AnyOf(events) = event {
        return sacrifice_on_attack_between(events, body);
    }
    let EventSpec::Batch {
        event,
        per: ir::BatchPer::Defender,
        count: None,
        including: None,
    } = event
    else {
        return None;
    };
    let EventSpec::Attack {
        attackers: ObjectFilter::Any,
        by: Some(attacker),
        defenders: AttackDefenders::Players(defender),
    } = event.as_ref()
    else {
        return None;
    };
    match (attacker, defender) {
        (One(AbilityController), One(EnchantedBy(attachment)))
            if matches!(attachment.as_ref(), ObjectRef::Source) && drain(body) =>
        {
            Some(attached_player_combat::drain_attacked_player())
        }
        (All, One(AbilityController)) if reattach(body) => {
            Some(attached_player_combat::reattach_to_attacking_player())
        }
        _ => None,
    }
}

fn sacrifice_on_attack_between(events: &[EventSpec], body: &ir::Program) -> Option<Lowered> {
    let [first, second] = events else {
        return None;
    };
    if attacks_from_aura_controller(first)? == attacks_from_aura_controller(second)?
        || !matches!(
            single_operation(body)?,
            Operation::Sacrifice {
                players: One(AbilityController),
                objects: ObjectSet::One(ObjectRef::Source),
                choose: None,
            }
        )
    {
        return None;
    }
    Some(attached_player_combat::sacrifice_on_attack_between())
}

fn attacks_from_aura_controller(event: &EventSpec) -> Option<bool> {
    let EventSpec::Batch {
        event,
        per: ir::BatchPer::Whole,
        count: None,
        including: None,
    } = event
    else {
        return None;
    };
    let EventSpec::Attack {
        attackers: ObjectFilter::Any,
        by: Some(attacker),
        defenders: AttackDefenders::PlayersAndPlaneswalkers(defender),
    } = event.as_ref()
    else {
        return None;
    };
    match (attacker, defender) {
        (One(AbilityController), One(EnchantedBy(source)))
            if matches!(source.as_ref(), ObjectRef::Source) =>
        {
            Some(true)
        }
        (One(EnchantedBy(source)), One(AbilityController))
            if matches!(source.as_ref(), ObjectRef::Source) =>
        {
            Some(false)
        }
        _ => None,
    }
}

fn drain(body: &ir::Program) -> bool {
    use Instruction::Effect;
    matches!(
        body.instructions.as_slice(),
        [
            Effect {
                operation: Operation::LoseLife {
                    players: One(EventOtherPlayer),
                    amount: Constant(2)
                },
                ..
            },
            Effect {
                operation: Operation::Draw {
                    players: One(AbilityController),
                    amount: Constant(1)
                },
                ..
            },
            Effect {
                operation: Operation::GainLife {
                    players: One(AbilityController),
                    amount: Constant(2)
                },
                ..
            },
        ]
    )
}

fn reattach(body: &ir::Program) -> bool {
    let [
        Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    matches!(
        single_operation(body),
        Some(Operation::AttachEach {
            actor: One(AbilityController),
            attachments: ObjectSet::One(ObjectRef::Source),
            count: None,
            hosts: Recipients::Players(One(EventSubject)),
            each_host: false,
        })
    )
}
