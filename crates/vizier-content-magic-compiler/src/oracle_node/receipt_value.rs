//! A number of the first ability that its reflexive ability reads: "that
//! card's mana value", "the exiled card's toughness", the X that was paid,
//! "that many" times or energy that were paid (rules 603.12 and 608.2h). The
//! reflexive ability reads a parameter. The creating program reads the one
//! object of the receipt, its own X or the paid amount, and captures the
//! number.
//!
//! Work: one read and one capture for each read of the reflexive ability, at
//! most `REFLEXIVE_VALUE_CAPTURES`.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, ObjectNumber, ObjectReduction,
    Operation, Register, ValueType,
};

use super::bindings::EventAmount;
use super::bindings::Scope;
use super::context::Lowering;

/// One number that the creating program captures.
#[derive(Clone, Copy, Debug)]
pub(super) enum Lifted {
    Object(ObjectNumber),
    /// The X that the creator announced or paid (rule 107.3).
    X,
    /// A number already evaluated by the creator.
    Computed(Register),
    /// How many objects the instruction moved: the creating program reads
    /// the expression at this place of `Lifting::counts`.
    Count(usize),
}

/// The reads that the reflexive ability being lowered makes of one result.
#[derive(Debug)]
pub(super) struct Lifting {
    /// The result whose object the reflexive ability can read.
    result: Option<u32>,
    /// The result is the creation of a token, which "that token" names.
    pub(super) token: bool,
    /// The result of the creator's payment that chose its X.
    paid_x: Option<u32>,
    /// The payments whose paid amounts the ability can read.
    paid: Vec<(u32, Register)>,
    /// The creator paid this instruction up to a printed bound.
    pub(super) repeated_mana: Option<(u32, u16)>,
    /// Bound values read from the public card that ended this reveal.
    pub(super) revealed: Vec<(u32, Register)>,
    /// The die results that the creator rolled (rule 706).
    rolled: Vec<(u32, Register)>,
    /// The one object of the receipt, when the reflexive body acts on it.
    object: Option<Register>,
    /// The excess damage that the creating instruction dealt (rule 120.10).
    excess: Option<Register>,
    pub(super) numbers: Vec<Lifted>,
    pub(super) counts: Vec<ir::Expr>,
    /// The object is the source of the prevented damage.
    pub(super) dealer: bool,
    /// The creator has the amount of its event, so the reflexive ability can
    /// read "that much".
    amount: bool,
}

impl Lifting {
    pub(super) fn new(
        result: Option<u32>,
        paid_x: Option<u32>,
        paid: Vec<(u32, Register)>,
    ) -> Self {
        Self {
            result,
            token: false,
            paid_x,
            paid,
            repeated_mana: None,
            revealed: Vec::new(),
            rolled: Vec::new(),
            object: None,
            excess: None,
            numbers: Vec::new(),
            counts: Vec::new(),
            dealer: false,
            amount: false,
        }
    }

    /// The reflexive ability can read "the result" of the creator's rolls.
    pub(super) fn with_rolls(mut self, rolled: Vec<(u32, Register)>) -> Self {
        self.rolled = rolled;
        self
    }

    /// The reflexive ability can read the amount of the creator's event.
    pub(super) fn with_amount(mut self, amount: EventAmount) -> Self {
        self.amount = matches!(amount, EventAmount::Available | EventAmount::Read(_));
        self
    }

    /// The reflexive ability can read "that excess damage".
    pub(super) fn with_excess(mut self, excess: Option<Register>) -> Self {
        self.excess = excess;
        self
    }

    pub(super) fn reads_object(&self) -> bool {
        self.object.is_some()
    }
}

/// The parameter for `object`, if it names the receipt's arrived object.
/// Repeated references in one reflexive body share the same parameter.
pub(super) fn object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Option<Register> {
    let lifting = lowering.lifting.as_mut()?;
    let result = lifting.result?;
    if !matches!(
        object,
        ir::ObjectRef::Result {
            phase: ir::ObjectPhase::After,
            ..
        } | ir::ObjectRef::Query { .. }
    ) || !names_receipt(object, result)
    {
        return None;
    }
    Some(
        *lifting
            .object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object)),
    )
}

/// Whether the reflexive ability triggered for the one token of `result`.
pub(super) fn has_token(lowering: &Lowering, result: u32) -> bool {
    lowering
        .lifting
        .as_ref()
        .is_some_and(|lifting| lifting.token && lifting.result == Some(result))
}

/// The parameter for "that token", in a reflexive ability that triggered for
/// one created token (rule 603.12).
pub(super) fn token(lowering: &mut Lowering, scope: &mut Scope, result: u32) -> Option<Register> {
    if !has_token(lowering, result) {
        return None;
    }
    let lifting = lowering.lifting.as_mut()?;
    Some(
        *lifting
            .object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object)),
    )
}

/// The parameter for the one source of the prevented damage. A reflexive
/// ability gets it as a capture of the body that creates the ability (rule
/// 603.12).
pub(super) fn dealer(lowering: &mut Lowering, scope: &mut Scope) -> Register {
    let Some(lifting) = lowering.lifting.as_mut() else {
        return *scope
            .dealer
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object));
    };
    lifting.dealer = true;
    *lifting
        .object
        .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object))
}

/// The parameter for `expr`, if it is a number of the receipt's object.
pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Option<Register> {
    let lifting = lowering.lifting.as_mut()?;
    if let ir::Expr::BoundValue(result) = expr
        && scope.offered_x != Some(result.0)
        && !scope
            .bound_numbers
            .iter()
            .any(|local| local.result == result.0)
        && let Some(&(_, value)) = lifting.revealed.iter().find(|(id, _)| *id == result.0)
    {
        lifting.numbers.push(Lifted::Computed(value));
        return Some(scope.emitter.parameter(ValueType::Int));
    }
    if let ir::Expr::Performed(result) = expr
        && let Some(&(_, amount)) = lifting.paid.iter().find(|(id, _)| *id == result.0)
    {
        lifting.numbers.push(Lifted::Computed(amount));
        return Some(scope.emitter.parameter(ValueType::Int));
    }
    if let ir::Expr::DieResult(result) = expr
        && let Some(&(_, rolled)) = lifting.rolled.iter().find(|(id, _)| *id == result.0)
    {
        lifting.numbers.push(Lifted::Computed(rolled));
        return Some(scope.emitter.parameter(ValueType::Int));
    }
    if matches!(expr, ir::Expr::Game(ir::GameValue::ExcessDamageThisWay))
        && let Some(excess) = lifting.excess
    {
        lifting.numbers.push(Lifted::Computed(excess));
        return Some(scope.emitter.parameter(ValueType::Int));
    }
    // The creator reads the amount and gives it on (rule 603.12).
    if matches!(expr, ir::Expr::EventAmount) && lifting.amount {
        lifting.numbers.push(Lifted::Count(lifting.counts.len()));
        lifting.counts.push(expr.clone());
        return Some(scope.emitter.parameter(ValueType::Int));
    }
    // A reflexive ability has no X of its own.
    let x = matches!(expr, ir::Expr::AnnouncedX)
        || matches!(expr, ir::Expr::BoundValue(named)
            if [lifting.result, lifting.paid_x].contains(&Some(named.0)));
    if x {
        lifting.numbers.push(Lifted::X);
        return Some(scope.emitter.parameter(ValueType::Int));
    }
    if let Some(objects) = measured(expr)
        && lifting
            .result
            .is_some_and(|result| counts_receipt(objects, result))
    {
        lifting.numbers.push(Lifted::Count(lifting.counts.len()));
        lifting.counts.push(expr.clone());
        return Some(scope.emitter.parameter(ValueType::Int));
    }
    let ir::Expr::ObjectProperty {
        object,
        property,
        information: ir::Information::CurrentOrLastKnown,
    } = expr
    else {
        return None;
    };
    if !lifting
        .result
        .is_some_and(|result| names_receipt(object, result))
    {
        return None;
    }
    let number = if matches!(property, ir::Property::ManaValue) {
        ObjectNumber::ManaValue
    } else if matches!(property, ir::Property::Power) {
        ObjectNumber::Power
    } else if matches!(property, ir::Property::Toughness) {
        ObjectNumber::Toughness
    } else {
        return None;
    };
    lifting.numbers.push(Lifted::Object(number));
    Some(scope.emitter.parameter(ValueType::Int))
}

/// "If the sacrificed creature was a Giant", in a reflexive ability: the
/// creator counts the objects of its receipt that passed the test as they
/// were (rule 608.2h), and the ability reads that number.
pub(super) fn tested_receipt(
    lowering: &Lowering,
    condition: &ir::Condition,
) -> Option<ir::Condition> {
    let result = lowering.lifting.as_ref()?.result?;
    let ir::Condition::ObjectMatches { object, filter } = condition else {
        return None;
    };
    let ir::ObjectRef::Result {
        result: named,
        index: 0,
        phase: ir::ObjectPhase::Before,
    } = object
    else {
        return None;
    };
    (named.0 == result).then(|| ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Matching {
            objects: Box::new(ir::ObjectSet::Transition {
                result: named.clone(),
                phase: ir::ObjectPhase::Before,
            }),
            filter: filter.clone(),
        })),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    })
}

/// "The first object of what that instruction moved."
fn names_receipt(object: &ir::ObjectRef, result: u32) -> bool {
    if let ir::ObjectRef::Result {
        result: named,
        index: 0,
        ..
    } = object
    {
        return named.0 == result;
    }
    let ir::ObjectRef::Query { objects, index: 0 } = object else {
        return false;
    };
    matches!(
        objects.as_ref(),
        ir::ObjectSet::Transition { result: named, .. } if named.0 == result
    )
}

/// "The number of cards discarded this way": what that instruction moved, or
/// those of them that pass a filter.
/// The set that a count or another value of a whole set reads.
fn measured(expr: &ir::Expr) -> Option<&ir::ObjectSet> {
    if let ir::Expr::CountObjects(objects)
    | ir::Expr::Aggregate { objects, .. }
    | ir::Expr::CountDistinct { objects, .. }
    | ir::Expr::LargestSharedGroup { objects, .. } = expr
    {
        Some(objects)
    } else {
        None
    }
}

fn counts_receipt(objects: &ir::ObjectSet, result: u32) -> bool {
    if let ir::ObjectSet::Matching { objects, .. } = objects {
        return counts_receipt(objects, result);
    }
    matches!(objects, ir::ObjectSet::Transition { result: named, .. } if named.0 == result)
}

/// Read each number and capture it, in the order of the reflexive ability's
/// parameters. The caller has the receipt's object for each number of an
/// object, and the X for each read of X.
pub(super) fn capture(
    scope: &mut Scope,
    object: Option<Register>,
    x: Option<Register>,
    numbers: &[Lifted],
) {
    for (tag, number) in (vizier_rules::REFLEXIVE_VALUE_CAPTURE_BASE..).zip(numbers) {
        let value = match (number, object, x) {
            (Lifted::Computed(amount), _, _) => *amount,
            (Lifted::X, _, Some(x)) => x,
            (Lifted::Object(number), Some(object), _) => {
                let value = scope.emitter.register(ValueType::Int);
                scope.emitter.require(Capability::StateQuery);
                scope.emitter.push(Operation::AggregateObjects {
                    out: value,
                    objects: object,
                    measure: vizier_rules::ObjectMeasure::Number(*number),
                    reduction: ObjectReduction::Sum,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                });
                value
            }
            // The caller has computed each count.
            (Lifted::Count(_), _, _) | (Lifted::X, _, None) | (Lifted::Object(_), None, _) => {
                continue;
            }
        };
        scope.emitter.capture(CaptureSpec {
            tag,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: tag,
            value,
        });
    }
}
