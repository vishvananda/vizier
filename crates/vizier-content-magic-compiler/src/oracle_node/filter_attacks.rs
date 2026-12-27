//! Relations of a combat: whom the candidate is attacking (rules 508.1 and
//! 508.5) and which creature it blocks or is blocked by (rule 509.1).

use oracle_ir_grammar::model::ir;
use vizier_content_magic::PermanentType;
use vizier_rules::{
    AttackedKind, BlockRole, ObjectPredicate, PairAct, PairRole, history_predicate,
};

use super::Inputs;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};

/// "Blocking it", "blocked by this creature". The atom reads the combat as
/// it is now, so the candidates must be present: a target, or the objects of
/// a selection that the program performs. A departed candidate of a trigger
/// keeps its opponents and not the side of the block.
pub(super) fn block(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    role: BlockRole,
    other: &ir::ObjectRef,
) -> Lowered<ObjectPredicate> {
    if !(inputs.reads.computed || inputs.present) || !inputs.reads.source {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("side of a block that a departed creature had"),
        ));
    }
    let other = super::object_input(lowering, scope, inputs.reads.computed, other)?;
    Ok(ObjectPredicate::BlockRelation {
        role,
        input: inputs.index(other),
    })
}

/// "Blocking a Goblin", "blocked by a Goblin": the member is asked of each
/// creature on the other side of the block.
pub(super) fn block_any(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    role: BlockRole,
    member: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    let member = Box::new(partner(lowering, scope, inputs, filter, member)?);
    Ok(ObjectPredicate::InBlockWith { role, member })
}

/// One side of an act of this turn that the candidate took, and the test of
/// the other side. No test accepts each partner.
pub(super) struct Act<'a> {
    pub(super) kind: PairAct,
    pub(super) role: PairRole,
    pub(super) partner: Option<&'a ir::ObjectFilter>,
}

/// "Blocked by a Zombie this turn", "crewed it this turn". The history keeps
/// what the partner was at the act (rule 608.2i), so the member may ask only
/// what that record answers.
pub(super) fn acted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    acts: &[Act<'_>],
) -> Lowered<ObjectPredicate> {
    let mut members = Vec::with_capacity(acts.len());
    for &Act {
        kind: act,
        role,
        partner,
    } in acts
    {
        let partner = match partner {
            None => any_creature(),
            Some(member) => recorded_member(lowering, scope, inputs, filter, member)?,
        };
        members.push(ObjectPredicate::ActedWith {
            act,
            role,
            partner: Box::new(partner),
        });
    }
    Ok(match <[ObjectPredicate; 1]>::try_from(members) {
        Ok([member]) => member,
        Err(members) => ObjectPredicate::Any(members),
    })
}

/// The partner of "was blocked" and "blocked this turn": each side of a
/// block is a creature (rule 509.1a).
pub(super) fn any_creature() -> ObjectPredicate {
    let creature = vizier_content_magic::RegionCardType::Permanent(PermanentType::Creature);
    ObjectPredicate::CardTypes(creature.runtime_bit())
}

fn recorded_member(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    member: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    let conjunctive = std::mem::replace(&mut inputs.conjunctive, false);
    let arrivals = std::mem::replace(&mut inputs.reads.arrivals, false);
    let card_subtypes = std::mem::replace(&mut inputs.reads.card_subtypes, false);
    let lowered = lowering.field("member", |lowering| {
        super::lower(lowering, scope, inputs, member)
    });
    inputs.conjunctive = conjunctive;
    inputs.reads.arrivals = arrivals;
    inputs.reads.card_subtypes = card_subtypes;
    let member = lowered?.unwrap_or_else(any_creature);
    if !history_predicate(&member) {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("quality that the record of an act does not keep"),
        ));
    }
    Ok(member)
}

/// "Paired with a creature with soulbond" (rule 702.95b).
pub(super) fn paired_with(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    member: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    let member = partner(lowering, scope, inputs, filter, member)?;
    Ok(ObjectPredicate::PairedWith(Box::new(member)))
}

/// The test of a creature that a relation ties to the candidate. The relation
/// is read as it is now, so the candidates must be present.
fn partner(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    member: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    if !(inputs.reads.computed || inputs.present) {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("relation that a departed creature had"),
        ));
    }
    // The test reads the other creature. No zone, arrival or card fact of
    // the candidate can come through it.
    let conjunctive = std::mem::replace(&mut inputs.conjunctive, false);
    let arrivals = std::mem::replace(&mut inputs.reads.arrivals, false);
    let card_subtypes = std::mem::replace(&mut inputs.reads.card_subtypes, false);
    let lowered = lowering.field("member", |lowering| {
        super::lower(lowering, scope, inputs, member)
    });
    inputs.conjunctive = conjunctive;
    inputs.reads.arrivals = arrivals;
    inputs.reads.card_subtypes = card_subtypes;
    let Some(member) = lowered? else {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("relation with any creature"),
        ));
    };
    Ok(member)
}

/// An atom whose kind says everything. It keeps the controller as the player
/// that the atom form holds.
fn reads_no_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    defender: AttackedKind,
) -> Lowered<ObjectPredicate> {
    let input = inputs.player(lowering, scope, &ir::PlayerRef::AbilityController)?;
    Ok(ObjectPredicate::AttackingPlayer { defender, input })
}

pub(super) fn defender(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    defenders: &ir::AttackDefenders,
) -> Lowered<ObjectPredicate> {
    use ir::AttackDefenders as D;
    let (kind, players) = match defenders {
        // Every attacking creature attacks some defender.
        D::Any => return Ok(ObjectPredicate::Attacking),
        D::Players(ir::PlayerSet::All) => {
            return reads_no_player(lowering, scope, inputs, AttackedKind::AnyPlayer);
        }
        D::Players(players) => (AttackedKind::Player, players),
        D::PlayersAndPlaneswalkers(players) => (AttackedKind::PlayerOrPlaneswalker, players),
        D::DefendingPlayers(players) => (AttackedKind::DefendingPlayer, players),
        D::Objects(ir::ObjectFilter::CardType(
            oracle_ir_grammar::model::mtg_types::CardType::Battle,
        )) => return reads_no_player(lowering, scope, inputs, AttackedKind::Battle),
        D::Objects(..) => {
            return Err(lowering.refuse(
                "AttackDefenders",
                defenders,
                NodeCapability::Engine("atom for an attacker of a described permanent"),
            ));
        }
        D::PlayersAttackedAlone(..) => {
            return Err(lowering.refuse(
                "AttackDefenders",
                defenders,
                NodeCapability::Engine("atom for the one attacker of a player"),
            ));
        }
    };
    // The atom names one player, or the opponents of one player. Another
    // set of players needs a set input.
    let opponents = match kind {
        AttackedKind::Player => Some(AttackedKind::OpponentPlayer),
        AttackedKind::PlayerOrPlaneswalker => Some(AttackedKind::OpponentPlayerOrPlaneswalker),
        AttackedKind::DefendingPlayer
        | AttackedKind::Battle
        | AttackedKind::AnyPlayer
        | AttackedKind::OpponentPlayer
        | AttackedKind::OpponentPlayerOrPlaneswalker => None,
    };
    let (kind, player) = if let ir::PlayerSet::One(player) = players {
        (kind, player)
    } else if let ir::PlayerSet::OpponentsOf(player) = players
        && let Some(kind) = opponents
    {
        (kind, player)
    } else {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("a filter atom for an attack on one of several players"),
        ));
    };
    let input = inputs.player(lowering, scope, player)?;
    Ok(ObjectPredicate::AttackingPlayer {
        defender: kind,
        input,
    })
}
