//! "Whenever a creature attacks you, an opponent, enchanted player ...": one
//! trigger for each attacker whose attack is one of the described defenders
//! (rules 508.3 and 508.5).
//!
//! The controller as the only defender is one atom of the subscription. Every
//! other description is a condition of the event, which reads the attacker
//! and its defending player by role and is tested once, as the attack is
//! declared (rule 603.2). The work is linear in the attackers.

use oracle_ir_grammar::model::ir;
use vizier_rules::ProgramKind;

use super::condition_frame::{self, Frame};
use super::context::{Lowered, Lowering, NodeCapability};
use super::event_attack;
use super::trigger::{NodeTrigger, spec};
use crate::{TriggerCapture, TriggerEventKind, TriggerObservationCondition, TriggerSubject};

/// The players of a defender description. `None` when every attack qualifies.
fn players<'a>(
    lowering: &mut Lowering,
    defenders: &'a ir::AttackDefenders,
) -> Lowered<Option<&'a ir::PlayerSet>> {
    match defenders {
        ir::AttackDefenders::Any => Ok(None),
        ir::AttackDefenders::Players(players)
        | ir::AttackDefenders::PlayersAndPlaneswalkers(players)
        | ir::AttackDefenders::DefendingPlayers(players) => Ok(Some(players)),
        ir::AttackDefenders::Objects(_) => Err(lowering.refuse(
            "AttackDefenders",
            defenders,
            NodeCapability::Engine("observer of attacks on a described permanent"),
        )),
        ir::AttackDefenders::PlayersAttackedAlone(_) => Err(lowering.refuse(
            "AttackDefenders",
            defenders,
            NodeCapability::Engine("observer of one attacker on a player"),
        )),
    }
}

/// The same kind of attack, on the one player `player`.
fn on_player(defenders: &ir::AttackDefenders, player: ir::PlayerRef) -> ir::ObjectFilter {
    let one = ir::PlayerSet::One(player);
    let defenders = match defenders {
        ir::AttackDefenders::Any | ir::AttackDefenders::Objects(_) => ir::AttackDefenders::Any,
        ir::AttackDefenders::Players(_) => ir::AttackDefenders::Players(one),
        ir::AttackDefenders::PlayersAttackedAlone(_) => {
            ir::AttackDefenders::PlayersAttackedAlone(one)
        }
        ir::AttackDefenders::PlayersAndPlaneswalkers(_) => {
            ir::AttackDefenders::PlayersAndPlaneswalkers(one)
        }
        ir::AttackDefenders::DefendingPlayers(_) => ir::AttackDefenders::DefendingPlayers(one),
    };
    ir::ObjectFilter::AttackingDefender(Box::new(defenders))
}

/// A player that the state of the game names without the event.
fn named(players: &ir::PlayerSet) -> Option<&ir::PlayerRef> {
    let ir::PlayerSet::One(player) = players else {
        return None;
    };
    (matches!(player, ir::PlayerRef::AbilityController)
        || matches!(player, ir::PlayerRef::EnchantedBy(source)
            if matches!(source.as_ref(), ir::ObjectRef::Source)))
    .then_some(player)
}

/// Whether the defending player of the event is one of `players`. `None` when
/// every player is.
fn member(players: &ir::PlayerSet) -> Option<ir::Condition> {
    let that = ir::PlayerRef::EventSubject;
    match players {
        ir::PlayerSet::All => None,
        ir::PlayerSet::Matching { binding, condition } => Some(ir::Condition::ExistsPlayer {
            players: ir::PlayerSet::One(that),
            binding: binding.clone(),
            condition: condition.clone(),
        }),
        ir::PlayerSet::DamageRecipients
        | ir::PlayerSet::Intersection(_)
        | ir::PlayerSet::Union(_)
        | ir::PlayerSet::One(_)
        | ir::PlayerSet::OpponentsOf(_)
        | ir::PlayerSet::OthersThan(_)
        | ir::PlayerSet::Targets(_)
        | ir::PlayerSet::DamagedBy(_)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::OpponentsAttackedBy { .. }
        | ir::PlayerSet::GainedLifeBy(_)
        | ir::PlayerSet::PlaneAffiliation { .. }
        | ir::PlayerSet::SuggestedIn(_)
        | ir::PlayerSet::AtAnnouncement(_)
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => Some(ir::Condition::PlayerIn {
            player: that,
            players: players.clone(),
        }),
    }
}

/// The number of creatures that attack `player` is one. It is one pass over the
/// battlefield for each tested attacker.
fn one_attacker(player: ir::PlayerRef) -> ir::Condition {
    let attacks = on_player(
        &ir::AttackDefenders::Players(ir::PlayerSet::One(player.clone())),
        player,
    );
    ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: attacks,
        })),
        test: ir::NumberTest::compare(ir::Comparison::Equal, ir::Expr::Constant(1)),
    }
}

/// One trigger for each described attacker of the described defenders.
pub(super) fn per_attacker(
    lowering: &mut Lowering,
    attackers: &ir::ObjectFilter,
    defenders: &ir::AttackDefenders,
) -> Lowered<NodeTrigger> {
    // "Attacks a player alone": an attack on the player, and no other
    // creature attacks that player (rule 506.5).
    let (defenders, alone) = match defenders {
        ir::AttackDefenders::PlayersAttackedAlone(players) => (
            std::borrow::Cow::Owned(ir::AttackDefenders::Players(players.clone())),
            true,
        ),
        ir::AttackDefenders::Any
        | ir::AttackDefenders::Players(_)
        | ir::AttackDefenders::PlayersAndPlaneswalkers(_)
        | ir::AttackDefenders::DefendingPlayers(_)
        | ir::AttackDefenders::Objects(_) => (std::borrow::Cow::Borrowed(defenders), false),
    };
    let defenders = defenders.as_ref();
    // "Whenever this creature attacks a battle": the event condition reads
    // the defender of the declared attacker.
    let battle = matches!(
        defenders,
        ir::AttackDefenders::Objects(ir::ObjectFilter::CardType(
            oracle_ir_grammar::model::mtg_types::CardType::Battle
        ))
    );
    let players = if battle {
        None
    } else {
        players(lowering, defenders)?
    };
    let source = matches!(
        attackers,
        ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
    );
    let you = matches!(
        players,
        Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    );
    let mut trigger = if source {
        spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source)
    } else {
        spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Any)
    };
    // The subscription reads "attacks you" beside the other qualities of the
    // attacker.
    let atom = you && !source && !alone;
    if !source {
        let described = if atom {
            std::borrow::Cow::Owned(ir::ObjectFilter::AllOf(vec![
                attackers.clone(),
                on_player(defenders, ir::PlayerRef::AbilityController),
            ]))
        } else {
            std::borrow::Cow::Borrowed(attackers)
        };
        trigger.object_filter = Some(event_attack::attacker_predicate(
            lowering, &described, None,
        )?);
    }
    let players = players.filter(|_| !atom);
    if players.is_none() && !battle {
        return Ok(NodeTrigger::single(trigger, true));
    }
    let test = if let Some(player) = players.and_then(named) {
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::EventSubject,
            filter: on_player(defenders, player.clone()),
        }
    } else if let Some(players) = players {
        let attacked = ir::Condition::ObjectMatches {
            object: ir::ObjectRef::EventSubject,
            filter: on_player(defenders, ir::PlayerRef::EventSubject),
        };
        // The player is tested first: a condition program takes the
        // player of the event before its object.
        match member(players) {
            Some(member) => ir::Condition::AllOf(vec![member, attacked]),
            None => attacked,
        }
    } else {
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::EventSubject,
            filter: ir::ObjectFilter::AttackingDefender(Box::new(defenders.clone())),
        }
    };
    let test = if alone {
        let player = players
            .and_then(named)
            .cloned()
            .unwrap_or(ir::PlayerRef::EventSubject);
        ir::Condition::AllOf(vec![test, one_attacker(player)])
    } else {
        test
    };
    let frame = Frame {
        slot: "attack defenders",
        general: true,
        source: true,
        subject_is_source: source,
        step_player: false,
        event_object: !source,
        // The test is one of the event, not of the resolving ability.
        event_object_present: !source,
        event_spell: false,
        source_attacked: false,
        // The condition is tested as the attack is declared, so the attacker
        // and the source are read as they are now.
        live: true,
    };
    let mut program = lowering.field("defenders", |lowering| {
        condition_frame::lower_with_event_player(lowering, &test, frame)
    })?;
    program.kind = ProgramKind::TriggerEventCondition;
    trigger.observation_condition = Some(TriggerObservationCondition::AtEvent {
        condition: Box::new(program),
        observation: None,
    });
    let mut trigger = NodeTrigger::single(trigger, true);
    // "That player" is the defending player, and the condition may read it.
    // Where only "you" are attacked it has another reading, so it is not
    // supplied.
    if !you && !battle {
        trigger.captures = Some(vec![TriggerCapture::DefendingPlayer]);
    }
    Ok(trigger)
}
