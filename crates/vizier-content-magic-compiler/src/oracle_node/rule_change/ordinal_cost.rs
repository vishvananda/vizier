//! "The first creature spell you cast each turn costs {2} less to cast": an
//! adjustment of the described spells that holds while its controller has
//! cast `ordinal - 1` of them this turn (rules 601.2f and 608.2i). The spell
//! being cast has no record yet (rule 601.2i).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use crate::oracle_node::condition_frame::{self, Frame};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::group::{self, NodePart, PartRole};
use crate::oracle_node::library_access;

const FRAME: Frame = Frame {
    slot: "spell ordinal",
    general: true,
    source: true,
    subject_is_source: false,
    step_player: false,
    event_object: false,
    event_object_present: false,
    event_spell: false,
    source_attacked: false,
    live: true,
};

/// The part of a cost rule whose spells are named by their place among the
/// casts of the turn. `None` is a change of another kind.
pub(in crate::oracle_node) fn ordinal_spell_cost(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    change: &ir::Change,
) -> Option<Lowered<NodePart>> {
    let ir::Change::PlayerRule(ir::PlayerRule::SpellCost {
        spells:
            spells @ ir::ObjectFilter::NthCast {
                ordinal,
                spells: described,
                by,
                scope,
            },
        modifier,
    }) = change
    else {
        return None;
    };
    Some(lower(
        lowering,
        players,
        spells,
        (ordinal, described, by.as_ref(), *scope),
        modifier,
    ))
}

fn lower(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
    (ordinal, described, by, scope): (
        &ir::Expr,
        &ir::ObjectFilter,
        Option<&ir::PlayerSet>,
        ir::CastScope,
    ),
    modifier: &ir::SpellCostModifier,
) -> Lowered<NodePart> {
    let condition = ordinal_condition(lowering, players, spells, (ordinal, described, by, scope))?;
    // No offer reads the count of the turn's casts.
    if super::offered_cost::states_offer(modifier) {
        return Err(lowering.refuse(
            "ObjectFilter",
            spells,
            NodeCapability::Engine("offered cost of a spell by its place in the turn"),
        ));
    }
    let program = super::spell_cost::spell_cost(lowering, players, described, modifier)?;
    let condition = match lowering.spell_cost_guard.take() {
        Some(guard) => ir::Condition::AllOf(vec![*guard, condition]),
        None => condition,
    };
    let condition = lowering.field("spells", |lowering| {
        condition_frame::lower(lowering, &condition, FRAME)
    })?;
    let mut part = group::part(library_access::restriction(program), PartRole::Printed);
    part.condition = Some(condition);
    Ok(part)
}

/// That the controller has cast `ordinal - 1` of the described spells this
/// turn, so the next one has the printed place.
pub(super) fn ordinal_condition(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
    (ordinal, described, by, scope): (
        &ir::Expr,
        &ir::ObjectFilter,
        Option<&ir::PlayerSet>,
        ir::CastScope,
    ),
) -> Lowered<ir::Condition> {
    let is_you = |players: &ir::PlayerSet| {
        matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    };
    // The condition counts the casts of the permanent's controller, so only
    // that player's spells have a place in the count.
    if !is_you(players) || by.is_some_and(|by| !is_you(by)) || scope != ir::CastScope::Turn {
        return Err(lowering.refuse(
            "ObjectFilter",
            spells,
            NodeCapability::Engine("spell ordinal of another caster or of the game"),
        ));
    }
    let Some(earlier) = (if let ir::Expr::Constant(ordinal) = ordinal {
        ordinal.checked_sub(1).filter(|earlier| *earlier >= 0)
    } else {
        None
    }) else {
        return Err(lowering.refuse(
            "ObjectFilter",
            spells,
            NodeCapability::Engine("computed spell ordinal"),
        ));
    };
    Ok(ir::Condition::Compare {
        left: ir::Expr::EventHistory {
            event: Box::new(ir::EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players: players.clone(),
                spells: described.clone(),
            }),
            window: ir::HistoryWindow::ThisTurn,
            measure: ir::HistoryMeasure::Occurrences,
        },
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value: ir::Expr::Constant(earlier),
        },
    })
}
