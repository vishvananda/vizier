//! Why a count of targets does not fit an announcement.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

/// What an announcement lacks for a count of targets (rule 601.2c). A group
/// takes printed bounds, a chosen X that is the whole count, or the counters
/// on the source.
pub(super) fn gap(count: &ir::Count) -> &'static str {
    use ir::{Count, Expr};
    match count {
        Count::UpTo(Expr::AnnouncedX) => "at most X targets",
        Count::Exactly(Expr::AnnouncedX) => "X targets beside other targets or costs",
        Count::PerPlayer { .. } => "one target group for each player of a set",
        Count::AsManyAsCan(..) => "as many targets as can be chosen",
        Count::Exactly(Expr::Constant(_))
        | Count::UpTo(Expr::Constant(_))
        | Count::AtLeast(Expr::Constant(_))
        | Count::Between {
            minimum: Expr::Constant(_),
            maximum: Expr::Constant(_),
        }
        | Count::All
        | Count::AnyNumber => "printed target count outside the bounded range",
        Count::Exactly(..) | Count::UpTo(..) | Count::AtLeast(..) | Count::Between { .. } => {
            "target count that the game computes at announcement"
        }
    }
}
