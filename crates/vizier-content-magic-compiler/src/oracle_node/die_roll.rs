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
    ActionKind, CaptureKind, CaptureSpec, DIE_DIFFERENT_CAPTURE, DIE_FACE_CAPTURES,
    DIE_LOW_CAPTURE, DIE_ODD_CAPTURE, DIE_RESULT_CAPTURE, DecisionKind, MAXIMUM_BOUNDED_ITEMS,
    Operation, Register, SelectorKind, ValueType,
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
    /// The two results of a roll in the order that the roller stated, by
    /// result number (rule 706.5).
    ordered: BTreeMap<u32, [Register; 2]>,
}

impl Rolls {
    /// Each roll so far: the result that names it and its register.
    pub(super) fn results(&self) -> impl Iterator<Item = (u32, Register)> + '_ {
        self.values.iter().map(|(&result, &value)| (result, value))
    }

    pub(super) fn rolled(&self) -> bool {
        self.latest.is_some()
    }
}

#[derive(Debug, Clone, Copy)]
enum Latest {
    One(Register),
    Several {
        sides: u32,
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
    let faces = sides;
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
            sides: faces,
            dice,
            total,
            odd,
            different,
        });
        return Ok(());
    }
    super::operation::apply(scope, ActionKind::RollDie, vec![player, sides], 1);
    one(scope);
    Ok(())
}

/// Roll a number of dice and keep the highest result. The other rolls never
/// happened (rule 706.6), so the later instructions read one result.
pub(super) fn keep_highest(
    lowering: &mut Lowering,
    scope: &mut Scope,
    action: &ir::KeywordAction,
    actor: &ir::PlayerSet,
    sides: u32,
    dice: &ir::Expr,
) -> Lowered<()> {
    if sides == 0 {
        return Err(lowering.refuse("KeywordAction", action, NodeCapability::Slot("die sides")));
    }
    let player = super::keyword_action::single_actor(lowering, scope, actor)?;
    let sides = scope.emitter.constant(i64::from(sides));
    let dice = lowering.field("amount", |lowering| {
        super::values::nonnegative(lowering, scope, dice)
    })?;
    super::operation::apply(
        scope,
        ActionKind::RollKeepHighest,
        vec![player, sides, dice],
        MAXIMUM_BOUNDED_ITEMS,
    );
    one(scope);
    Ok(())
}

/// Read the one result of the roll that was just made.
fn one(scope: &mut Scope) {
    let value = captured(scope, DIE_RESULT_CAPTURE);
    scope.die_rolls.latest = Some(Latest::One(value));
    if let Some(result) = scope.result.filter(|id| *id != u32::MAX) {
        scope.die_rolls.values.insert(result, value);
        scope.die_rolls.totals.clear();
    }
}

/// Roll two dice as one roll; the roller states which result comes first and
/// the other comes second (rule 706.5).
pub(super) fn roll_two_in_order(
    lowering: &mut Lowering,
    scope: &mut Scope,
    action: &ir::KeywordAction,
    actor: &ir::PlayerSet,
    sides: u32,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse("KeywordAction", action, NodeCapability::Slot(gap)))
    };
    let Some(result) = scope.result.filter(|id| *id != u32::MAX) else {
        return refuse(lowering, "die order without a result");
    };
    if !(1..=u32::from(vizier_rules::NUMBER_RANGE_MAX)).contains(&sides)
        || !matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    {
        return refuse(lowering, "die order of this roll");
    }
    let dice = ir::Expr::Constant(2);
    roll(lowering, scope, action, actor, sides, Some(&dice))?;
    let Some(Latest::Several { total, .. }) = scope.die_rolls.latest else {
        return refuse(lowering, "die order of this roll");
    };
    let low = captured(scope, DIE_LOW_CAPTURE);
    let high = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtract {
        out: high,
        left: total,
        right: low,
    });
    let first = super::listed_choice::ask_from(
        scope,
        SelectorKind::NumberPairOptions,
        vec![low, high],
        DecisionKind::Branch,
        ValueType::Int,
        2,
    );
    super::listed_choice::read(scope, first);
    let second = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtract {
        out: second,
        left: total,
        right: first,
    });
    scope.die_rolls.ordered.insert(result, [first, second]);
    Ok(())
}

/// The result that the roller put at this place.
pub(super) fn read_ordered(
    lowering: &mut Lowering,
    scope: &Scope,
    expr: &ir::Expr,
    result: u32,
    index: u32,
) -> Lowered<Register> {
    usize::try_from(index)
        .ok()
        .and_then(|index| scope.die_rolls.ordered.get(&result)?.get(index).copied())
        .ok_or_else(|| {
            lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("die result of a roll of another program"),
            )
        })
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

/// How many dice of the roll show a face that passes the test. A die of at
/// most six sides has a count for each face.
fn showing(
    scope: &mut Scope,
    sides: u32,
    comparison: &ir::Comparison,
    value: &ir::Expr,
) -> Option<Register> {
    let ir::Expr::Constant(value) = value else {
        return None;
    };
    if sides > 6 {
        return None;
    }
    let mut counts = Vec::new();
    for (face, tag) in (1..=i64::from(sides)).zip(DIE_FACE_CAPTURES) {
        let shows = match comparison {
            ir::Comparison::Equal => face == *value,
            ir::Comparison::Less => face < *value,
            ir::Comparison::LessOrEqual => face <= *value,
            ir::Comparison::Greater => face > *value,
            ir::Comparison::GreaterOrEqual => face >= *value,
            ir::Comparison::NotEqual
            | ir::Comparison::SameParity
            | ir::Comparison::DifferentParity => return None,
        };
        if shows {
            counts.push(tag);
        }
    }
    let mut total = scope.emitter.constant(0);
    for tag in counts {
        let count = captured(scope, tag);
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedAdd {
            out,
            left: total,
            right: count,
        });
        total = out;
    }
    Some(total)
}

/// The greatest number of dice of the roll that show the same face.
fn most_equal(scope: &mut Scope, sides: u32) -> Option<Register> {
    if sides > 6 {
        return None;
    }
    let mut most = scope.emitter.constant(0);
    for (_, tag) in (1..=sides).zip(DIE_FACE_CAPTURES) {
        let count = captured(scope, tag);
        // The greater of two is the first and what the second has beyond it.
        let beyond = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedSubtractFloorZero {
            out: beyond,
            left: count,
            right: most,
        });
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedAdd {
            out,
            left: most,
            right: beyond,
        });
        most = out;
    }
    Some(most)
}

/// A number of the roll that "those results" names (rule 706.2).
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
        (Some(Latest::Several { sides, .. }), ir::DiceMeasure::Matching(comparison, value)) => {
            showing(scope, sides, comparison, value)
        }
        (Some(Latest::Several { sides, .. }), ir::DiceMeasure::MostEqual) => {
            most_equal(scope, sides)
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
