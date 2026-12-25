//! Die rolls (rule 706). One engine action rolls the die and captures the
//! result; the later instructions read that value, so a results table is an
//! ordinary conditional instruction for each row (rule 706.2).
//!
//! A roll of several dice is one action too. Its receipt holds the total, the
//! number of odd results and the number of different results, and every later
//! read of "those results" composes these.
//!
//! Work: one draw from the match's random source for each die, at most the
//! item bound.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DIE_DIFFERENT_CAPTURE, DIE_ODD_CAPTURE,
    DIE_RESULT_CAPTURE, MAXIMUM_BOUNDED_ITEMS, Operation, Register, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};

/// The die results that later instructions can read, by result number.
#[derive(Debug, Default)]
pub(super) struct Rolls {
    values: BTreeMap<u32, Register>,
    /// A modified result is determined once (rule 706.2). Each row of a
    /// results table repeats the same expression and reads this value.
    totals: Vec<(String, Register)>,
    /// The roll that "those results" names.
    latest: Option<Latest>,
}

impl Rolls {
    pub(super) fn rolled(&self) -> bool {
        self.latest.is_some()
    }
}

#[derive(Debug, Clone, Copy)]
enum Latest {
    One(Register),
    Several {
        dice: Register,
        total: Register,
        odd: Register,
        different: Register,
    },
}

/// Roll one die.
pub(super) fn roll(
    lowering: &mut Lowering,
    scope: &mut Scope,
    action: &ir::KeywordAction,
    actor: &ir::PlayerSet,
    sides: u32,
    times: Option<&ir::Expr>,
) -> Lowered<()> {
    if sides == 0 {
        return Err(lowering.refuse("KeywordAction", action, NodeCapability::Slot("die sides")));
    }
    let player = super::keyword_action::single_actor(lowering, scope, actor)?;
    let sides = scope.emitter.constant(i64::from(sides));
    if let Some(times) = times {
        let dice = lowering.field("times", |lowering| {
            super::values::nonnegative(lowering, scope, times)
        })?;
        super::operation::apply(
            scope,
            ActionKind::RollDice,
            vec![player, sides, dice],
            MAXIMUM_BOUNDED_ITEMS,
        );
        let total = captured(scope, DIE_RESULT_CAPTURE);
        let odd = captured(scope, DIE_ODD_CAPTURE);
        let different = captured(scope, DIE_DIFFERENT_CAPTURE);
        scope.die_rolls.latest = Some(Latest::Several {
            dice,
            total,
            odd,
            different,
        });
        return Ok(());
    }
    super::operation::apply(scope, ActionKind::RollDie, vec![player, sides], 1);
    let value = captured(scope, DIE_RESULT_CAPTURE);
    scope.die_rolls.latest = Some(Latest::One(value));
    if let Some(result) = scope.result.filter(|id| *id != u32::MAX) {
        scope.die_rolls.values.insert(result, value);
        scope.die_rolls.totals.clear();
    }
    Ok(())
}

/// Read one captured number of the roll at once: a later roll replaces it.
fn captured(scope: &mut Scope, tag: u16) -> Register {
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    });
    let value = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::LoadCapture {
        out: value,
        capture_tag: tag,
    });
    value
}

/// A number of the roll that "those results" names (rule 706.2). A count of
/// the results over or equal to a number is not in the receipt.
pub(super) fn measure(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    measure: &ir::DiceMeasure,
) -> Lowered<Register> {
    let read = match (scope.die_rolls.latest, measure) {
        (Some(Latest::One(value)), ir::DiceMeasure::Result | ir::DiceMeasure::Total) => Some(value),
        (Some(Latest::Several { total, .. }), ir::DiceMeasure::Total) => Some(total),
        (Some(Latest::Several { different, .. }), ir::DiceMeasure::Different) => Some(different),
        (
            Some(Latest::Several { dice, odd, .. }),
            ir::DiceMeasure::Matching(ir::Comparison::SameParity, value),
        ) => {
            if let ir::Expr::Constant(1) = value.as_ref() {
                Some(odd)
            } else if let ir::Expr::Constant(0) = value.as_ref() {
                let even = scope.emitter.register(ValueType::Int);
                scope.emitter.push(Operation::CheckedSubtract {
                    out: even,
                    left: dice,
                    right: odd,
                });
                Some(even)
            } else {
                None
            }
        }
        _ => None,
    };
    read.ok_or_else(|| {
        lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("this count of the results of a roll"),
        )
    })
}

/// What the die of this result showed.
pub(super) fn read(
    lowering: &mut Lowering,
    scope: &Scope,
    expr: &ir::Expr,
    result: u32,
) -> Lowered<Register> {
    scope.die_rolls.values.get(&result).copied().ok_or_else(|| {
        lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("die result of a roll of another program"),
        )
    })
}

/// A die result with a modifier that reads the game. The sum is computed
/// where the roll still describes the game, and then only read. `None` leaves
/// every other expression, and a fixed modifier, to the ordinary arithmetic.
pub(super) fn modified(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Option<Lowered<Register>> {
    let (left, right, subtract) = sum(expr)?;
    let result = die_of(left).or_else(|| die_of(right))?;
    let value = *scope.die_rolls.values.get(&result)?;
    if fixed(left) && fixed(right) {
        return None;
    }
    let Ok(key) = serde_json::to_string(expr) else {
        return Some(Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Binding("modified die result"),
        )));
    };
    if let Some((_, total)) = scope.die_rolls.totals.iter().find(|(seen, _)| *seen == key) {
        return Some(Ok(*total));
    }
    // The value must be visible to every later instruction, and nothing may
    // have changed the game since the roll.
    let block = scope.emitter.current_block();
    let unchanged = scope.emitter.at_root()
        && block
            .iter()
            .position(|operation| {
                matches!(operation, Operation::LoadCapture { out, .. } if *out == value)
            })
            .and_then(|roll| block.get(roll..))
            .is_some_and(|since| since.iter().all(vizier_rules::choice_prefix::read_only));
    if !unchanged {
        return Some(Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("die modifier read after the roll"),
        )));
    }
    let operands = super::values::lower_int(lowering, scope, left).and_then(|left| {
        super::values::lower_int(lowering, scope, right).map(|right| (left, right))
    });
    Some(operands.map(|(left, right)| {
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(if subtract {
            Operation::CheckedSubtract { out, left, right }
        } else {
            Operation::CheckedAdd { out, left, right }
        });
        scope.die_rolls.totals.push((key, out));
        out
    }))
}

fn sum(expr: &ir::Expr) -> Option<(&ir::Expr, &ir::Expr, bool)> {
    if let ir::Expr::Add(left, right) = expr {
        Some((left, right, false))
    } else if let ir::Expr::Subtract(left, right) = expr {
        Some((left, right, true))
    } else {
        None
    }
}

/// The die result inside a sum.
fn die_of(expr: &ir::Expr) -> Option<u32> {
    if let ir::Expr::DieResult(result) = expr {
        return Some(result.0);
    }
    sum(expr).and_then(|(left, right, _)| die_of(left).or_else(|| die_of(right)))
}

/// An operand whose value no later instruction can change.
fn fixed(expr: &ir::Expr) -> bool {
    matches!(
        expr,
        ir::Expr::Constant(..) | ir::Expr::AnnouncedX | ir::Expr::DieResult(..)
    ) || sum(expr).is_some_and(|(left, right, _)| fixed(left) && fixed(right))
}
