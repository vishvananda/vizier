//! "Can't cast spells" for players that only a permanent can name: the player
//! that it attacks, and each player that has cast such a spell this turn
//! (rule 101.2).
use super::prohibition::{self, refuse};
use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, Program, ProgramKind, ProhibitedAct, ProhibitedPlayers};

use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering};

/// The program of such a rule. `None` leaves the rule to the other owners.
pub(super) fn program(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    action: &ir::PlayerAction,
) -> Lowered<Option<Program>> {
    let ir::PlayerAction::CastSpell {
        from: None,
        filter: spells,
    } = action
    else {
        return Ok(None);
    };
    // "Each player who has cast such a spell this turn can't cast additional
    // ones" is a limit of one such spell each turn.
    if has_cast_one(players, spells) {
        return prohibition::one_spell_a_turn(lowering, &ir::PlayerSet::All, rule, spells)
            .map(Some);
    }
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::DefendingPlayerOf(source))
            if matches!(source.as_ref(), ir::ObjectRef::Source)
    ) {
        return Ok(None);
    }
    let mut scope = Scope::default();
    let (predicate, inputs) = lowering.field("CastSpell", |lowering| {
        prohibition::described(lowering, &mut scope, spells, |lowering| {
            refuse(lowering, rule, "no prohibition reads this spell filter")
        })
    })?;
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::CastSpell(ProhibitedPlayers::DefendingPlayer),
        predicate,
        inputs,
    });
    Ok(Some(
        scope.emitter.finish(ProgramKind::ContinuousContribution),
    ))
}

/// The players who have cast at least one of `spells` this turn.
fn has_cast_one(players: &ir::PlayerSet, spells: &ir::ObjectFilter) -> bool {
    let ir::PlayerSet::Matching {
        binding: ir::LoopBinding(binding),
        condition,
    } = players
    else {
        return false;
    };
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisTurn,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition.as_ref()
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: ir::PlayerSet::One(ir::PlayerRef::Bound(ir::LoopBinding(caster))),
            spells: cast,
        } if caster == binding && same_spells(cast, spells)
    )
}

fn same_spells(counted: &ir::ObjectFilter, forbidden: &ir::ObjectFilter) -> bool {
    matches!(
        (serde_json::to_value(counted), serde_json::to_value(forbidden)),
        (Ok(counted), Ok(forbidden)) if counted == forbidden
    )
}
