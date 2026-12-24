//! Relations of a combat: whom the candidate is attacking (rules 508.1 and
//! 508.5) and which creature it blocks or is blocked by (rule 509.1).

use oracle_ir_grammar::model::ir;
use vizier_rules::{AttackedKind, BlockRole, ObjectPredicate};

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
        D::Players(players) => (AttackedKind::Player, players),
        D::PlayersAndPlaneswalkers(players) => (AttackedKind::PlayerOrPlaneswalker, players),
        D::DefendingPlayers(players) => (AttackedKind::DefendingPlayer, players),
        D::Objects(..) => {
            return Err(lowering.refuse(
                "AttackDefenders",
                defenders,
                NodeCapability::Engine("atom for an attacker of a described permanent"),
            ));
        }
    };
    // The atom names one player. A set of players needs a set input.
    let ir::PlayerSet::One(player) = players else {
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
