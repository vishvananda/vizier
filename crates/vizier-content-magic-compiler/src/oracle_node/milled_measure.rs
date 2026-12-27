//! "Mill three cards, then ... the total mana value of those cards": the
//! instruction that follows a mill reads what the mill moved (rules 701.17c
//! and 608.2h). The mill then reports its arrivals, in any block.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::Register;

use super::bindings::Scope;
use super::context::{Lowered, Lowering};

/// A measure of earlier objects that no result names: the cards of the mill
/// just before, or else what the trigger's grouped event or a reveal of each
/// player answers. `None` when `expr` is neither.
pub(super) fn earlier(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Option<Lowered<Register>> {
    if measures_milled(expr)
        && let Some(milled) = scope.milled
    {
        return Some(Ok(super::aggregate::total(
            scope,
            milled,
            vizier_rules::ObjectNumber::ManaValue,
            vizier_rules::ObjectReduction::Sum,
        )));
    }
    super::earlier_measure::lower(lowering, scope, expr)
}

/// Make the mill that the current block ends with report its arrivals, when
/// the instruction after it measures them. A scry, a choice or another move
/// between the two keeps the refusal. One walk of the next instruction.
pub(super) fn bind(scope: &mut Scope, operation: &ir::Operation, next: Option<&ir::Instruction>) {
    let ir::Operation::Mill {
        players: ir::PlayerSet::One(miller),
        ..
    } = operation
    else {
        return;
    };
    let Some(next @ (ir::Instruction::Effect { .. } | ir::Instruction::Optional { .. })) = next
    else {
        return;
    };
    let mut reader = Reader::default();
    next.walk(&mut reader);
    // "A spell from among them" reads the mill of another player. The
    // measure is of a mill of the controller.
    let own = matches!(miller, ir::PlayerRef::AbilityController);
    let reads = if own { reader.measure } else { reader.cards };
    if !reads {
        return;
    }
    let Some(made) = scope.emitter.current_block().last().cloned() else {
        return;
    };
    if let Some(arrivals) = scope.emitter.made_arrivals(&made) {
        scope.milled = Some(arrivals);
        // The cards are in their new zone only after the move commits.
        scope.counts_after_change = true;
    }
}

/// "The total mana value of those cards", about the cards of a mill that no
/// instruction result names.
fn measures_milled(expr: &ir::Expr) -> bool {
    matches!(
        expr,
        ir::Expr::Earlier {
            what: ir::EarlierObjects::Milled,
            measure: ir::ObjectMeasure::Total(ir::Property::ManaValue),
            result: None,
            filter: None,
            by: None,
        }
    )
}

/// The cards of the mill just before, which "them" names.
pub(super) fn names_milled(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::Earlier {
            what: ir::EarlierObjects::Milled,
            by: None,
        }
    )
}

#[derive(Default)]
struct Reader {
    measure: bool,
    cards: bool,
}

impl Visitor for Reader {
    fn expr(&mut self, expr: &ir::Expr) -> bool {
        self.measure |= measures_milled(expr);
        true
    }

    fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
        self.cards |= names_milled(set);
        true
    }
}
