//! "No more than two creatures can attack you each combat" (rules 508.1c and
//! 508.1d). The source holds the cap; it limits the attackers of its
//! controller or of itself.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{AttackCap, MAXIMUM_ATTACK_CAP, Operation, Program, ProgramKind, ProhibitedAct};

use super::NodeAbility;
use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Emitter;

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    defender: &ir::Recipients,
    amount: &ir::Expr,
) -> Lowered<NodeAbility> {
    let itself = if matches!(
        defender,
        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    ) {
        false
    } else if matches!(
        defender,
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) {
        true
    } else {
        return refuse(lowering, ability, "attack limit of these defenders");
    };
    let limit = if let ir::Expr::Constant(limit) = amount {
        u8::try_from(*limit).ok()
    } else {
        None
    };
    let Some(limit) = limit.filter(|limit| (1..=MAXIMUM_ATTACK_CAP).contains(limit)) else {
        return refuse(lowering, ability, "attack limit of this number");
    };
    let mut emitter = Emitter::default();
    emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::AttackedAtMost(AttackCap { limit, itself }),
        predicate: None,
        inputs: Vec::new(),
    });
    Ok(NodeAbility::Static(
        super::static_ability::source_contribution(
            emitter.finish(ProgramKind::ContinuousContribution),
            Vec::new(),
            false,
        ),
    ))
}

/// "Each opponent must attack with at least one creature each combat if
/// able", with or without "you or a planeswalker you control" (rule 508.1d).
/// `None` is another rule.
pub(super) fn demand(players: &ir::PlayerSet, changes: &[ir::Change]) -> Option<Program> {
    let opponents = matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    );
    let [
        ir::Change::PlayerRule(ir::PlayerRule::MustAttack {
            attackers,
            defenders,
            count: Some((ir::Comparison::GreaterOrEqual, ir::Expr::Constant(1))),
        }),
    ] = changes
    else {
        return None;
    };
    let creatures = matches!(
        attackers,
        ir::ObjectFilter::Any | ir::ObjectFilter::CardType(CardType::Creature)
    );
    if !opponents || !creatures {
        return None;
    }
    let of_controller = if matches!(defenders, ir::AttackDefenders::Any) {
        false
    } else if matches!(
        defenders,
        ir::AttackDefenders::PlayersAndPlaneswalkers(ir::PlayerSet::One(
            ir::PlayerRef::AbilityController
        ))
    ) {
        true
    } else {
        return None;
    };
    let mut emitter = Emitter::default();
    emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::DemandsAttack { of_controller },
        predicate: None,
        inputs: Vec::new(),
    });
    Some(emitter.finish(ProgramKind::ContinuousContribution))
}

fn refuse(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    gap: &'static str,
) -> Lowered<NodeAbility> {
    Err(lowering.refuse("Ability", ability, NodeCapability::Engine(gap)))
}
