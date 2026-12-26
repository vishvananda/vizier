//! "For each {R}{R} spent to cast it, it gets +1/+0 and gains trample and
//! haste": a change of this kind made a computed number of times adds up.
//! The object gets that many times the printed change of power and toughness,
//! and each keyword once, when the number is not zero (rule 702.19f and
//! 702.10c make another instance of them redundant).
//!
//! Work: one lowering of one instruction.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::bindings::Scope;
use super::context::Lowered;

/// `None` is another repeated instruction.
pub(super) fn lower(
    lowering: &mut super::context::Lowering,
    scope: &mut Scope,
    times: &ir::Expr,
    body: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation: evaluation @ ir::EffectEvaluation::Snapshot,
    } = body
    else {
        return None;
    };
    let scaled = |each: &ir::Expr| {
        let ir::Expr::Constant(each) = each else {
            return None;
        };
        Some(if *each == 0 {
            ir::Expr::Constant(0)
        } else if *each == 1 {
            times.clone()
        } else {
            ir::Expr::Multiply(Box::new(times.clone()), Box::new(ir::Expr::Constant(*each)))
        })
    };
    let mut total = Vec::with_capacity(changes.len());
    for change in changes {
        total.push(if let ir::Change::Pump { power, toughness } = change {
            ir::Change::Pump {
                power: scaled(power)?,
                toughness: scaled(toughness)?,
            }
        } else if matches!(
            change,
            ir::Change::GrantKeyword(ir::Keyword::Trample | ir::Keyword::Haste)
        ) {
            change.clone()
        } else {
            return None;
        });
    }
    let made = ir::Condition::Compare {
        left: times.clone(),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::Greater,
            value: ir::Expr::Constant(0),
        },
    };
    let then = ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: ir::ResultId(u32::MAX),
            operation: ir::Operation::CreateContinuousEffect {
                source: source.clone(),
                affected: affected.clone(),
                changes: total,
                duration: duration.clone(),
                evaluation: evaluation.clone(),
            },
        }],
    };
    let otherwise = ir::Program {
        instructions: Vec::new(),
    };
    Some(super::flow::lower_if(
        lowering, scope, &made, &then, &otherwise,
    ))
}
