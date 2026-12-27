//! "An opponent chooses one of them. Return that card to your hand. Return
//! the other": the second move of a pair of targets takes one card at most,
//! because the chosen one left its zone (rule 400.7).
//!
//! Work: one visit of each instruction.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use oracle_ir_grammar::model::ir;

use super::bindings::Scope;

#[derive(Clone, Debug, Default)]
pub(super) struct Pairs {
    /// By selection: the slot of which it takes one object.
    chosen: BTreeMap<u32, u16>,
    /// The slots of which a move took the chosen object away.
    taken: BTreeSet<u16>,
}

/// Remember a choice of one of the targets of a slot and the move of the
/// chosen one.
pub(super) fn note(scope: &mut Scope, result: u32, operation: &ir::Operation) {
    if let ir::Operation::ChooseObjects {
        objects: ir::ObjectSet::Targets(slot),
        count:
            ir::Count::AsManyAsCan(ir::Expr::Constant(1)) | ir::Count::Exactly(ir::Expr::Constant(1)),
        ..
    } = operation
    {
        scope.pairs.chosen.insert(result, slot.0);
    }
    if let ir::Operation::Move {
        objects: ir::ObjectSet::Selected(selection),
        ..
    } = operation
        && let Some(slot) = scope.pairs.chosen.get(&selection.0)
    {
        scope.pairs.taken.insert(*slot);
    }
}

/// Whether this move of the targets of a slot takes one object at most.
pub(super) fn one_left(scope: &Scope, operation: &ir::Operation) -> bool {
    matches!(operation, ir::Operation::Move { objects: ir::ObjectSet::Targets(slot), .. }
        if scope.pairs.taken.contains(&slot.0)
            && scope.bindings.group(slot.0).is_some_and(|group| group.maximum == 2))
}
