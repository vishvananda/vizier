//! "Up to twice X targets": a count that is the announced X times a printed
//! factor, plus a printed number (rules 601.2b and 601.2c).
//!
//! Work: one walk of at most three nodes of the expression.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::bindings::Scope;
use crate::TargetSpecPredicateInput;

/// None for a value that the game computes from anything else, and for a
/// plain X, which the caller reads.
pub(super) fn read(value: &ir::Expr, scope: &Scope) -> Option<TargetSpecPredicateInput> {
    let (factor, plus) = if let ir::Expr::Add(left, right) = value {
        match (constant(left), constant(right)) {
            (Some(plus), _) => (right.as_ref(), plus),
            (None, Some(plus)) => (left.as_ref(), plus),
            (None, None) => return None,
        }
    } else {
        (value, 0)
    };
    let (number, times) = if let ir::Expr::Multiply(left, right) = factor {
        match (constant(left), constant(right)) {
            (Some(times), _) => (right.as_ref(), times),
            (None, Some(times)) => (left.as_ref(), times),
            (None, None) => return None,
        }
    } else {
        (factor, 1)
    };
    (matches!(number, ir::Expr::AnnouncedX) && scope.variable_x && (times, plus) != (1, 0))
        .then_some(TargetSpecPredicateInput::ScaledX { times, plus })
}

fn constant(value: &ir::Expr) -> Option<u8> {
    let ir::Expr::Constant(number) = value else {
        return None;
    };
    u8::try_from(*number).ok()
}
