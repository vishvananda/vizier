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

/// The printed part of an exact count that adds one target per kick.
pub(super) fn per_kick(count: &ir::Count) -> Option<u16> {
    let ir::Count::Exactly(value) = count else {
        return None;
    };
    let (number, base) = if let ir::Expr::Add(left, right) = value {
        match (constant(left), constant(right)) {
            (Some(base), _) => (right.as_ref(), base),
            (None, Some(base)) => (left.as_ref(), base),
            (None, None) => return None,
        }
    } else {
        (value, 0)
    };
    matches!(number, ir::Expr::TimesKicked(ir::ObjectRef::Source)).then_some(u16::from(base))
}

fn constant(value: &ir::Expr) -> Option<u8> {
    let ir::Expr::Constant(number) = value else {
        return None;
    };
    u8::try_from(*number).ok()
}

#[cfg(test)]
mod tests {
    use super::per_kick;
    use oracle_ir_grammar::model::ir::{Count, Expr, ObjectRef};

    #[test]
    fn exact_target_counts_separate_kicks_from_the_chosen_x() {
        let kicks = || Expr::TimesKicked(ObjectRef::Source);
        let add = |a, b| Expr::Add(Box::new(a), Box::new(b));
        assert_eq!(per_kick(&Count::Exactly(kicks())), Some(0));
        assert_eq!(
            per_kick(&Count::Exactly(add(Expr::Constant(1), kicks()))),
            Some(1)
        );
        assert_eq!(
            per_kick(&Count::Exactly(add(kicks(), Expr::Constant(2)))),
            Some(2)
        );
        assert_eq!(per_kick(&Count::Exactly(Expr::AnnouncedX)), None);
        assert_eq!(
            per_kick(&Count::Exactly(add(kicks(), Expr::AnnouncedX))),
            None
        );
        assert_eq!(per_kick(&Count::UpTo(kicks())), None);
    }
}
