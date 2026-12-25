//! The number of spells that were cast before the spell of the trigger
//! event: "cast before that spell this turn" (rules 601.2i and 608.2h).
//! The number is fixed as the spell is cast, so the trigger stores it.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir::ir;
use vizier_rules::{Register, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};

/// The stored number that a trigger body reads, and its register.
#[derive(Clone, Copy, Debug)]
pub(super) struct Read {
    pub(super) casts: crate::PriorCasts,
    register: Register,
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    value: &ir::Expr,
) -> Lowered<Register> {
    let Some(casts) = counted(value) else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("number at an earlier moment"),
        ));
    };
    match scope.prior_casts {
        Some(read) if read.casts == casts => Ok(read.register),
        Some(_) => Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("two stored numbers of earlier casts"),
        )),
        None => {
            let register = scope.emitter.parameter(ValueType::Int);
            scope.prior_casts = Some(Read { casts, register });
            Ok(register)
        }
    }
}

/// The casts of this turn of one kind of spell, by all players or by "you".
fn counted(value: &ir::Expr) -> Option<crate::PriorCasts> {
    let ir::Expr::EventHistory {
        event,
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::Occurrences,
    } = value
    else {
        return None;
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells,
    } = event.as_ref()
    else {
        return None;
    };
    let by_you = matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    );
    if !by_you && !matches!(players, ir::PlayerSet::All) {
        return None;
    }
    Some(crate::PriorCasts {
        qualifier: super::filter::cast_qualifier(spells)?,
        by_you,
    })
}
