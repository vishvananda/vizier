//! An activated ability's own change to its generic mana cost:
//! `ir::ActivationRule::Cost`.
//!
//! One form covers each printed kind: the printed generic amount, multiplied
//! by the value of a read-only program of the ability's source and the
//! activating player. A condition counts one when it holds and zero when it
//! does not. The engine runs the program once, as it determines the total
//! cost (rules 601.2f and 602.2b).

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{ColoredCostReduction, reads_only};
use vizier_rules::{Program, ProgramKind};

use super::bindings::{Bindings, Scope};
use super::condition_frame::{self, Frame};
use super::context::{Lowered, Lowering, NodeCapability};
use super::values;
use crate::{ActivationCostAdjustment, ActivationCostCount, ActivationCostDirection};
use vizier_content_magic::ActivationTargetNumber;

const TYPE: &str = "SpellCostModifier";
const GAP: &str = "no cost program states this generic activation cost change";

/// The cost is determined while the source is still where the ability
/// functions, so a condition can read it.
const FRAME: Frame = Frame {
    slot: "activation cost condition",
    general: true,
    source: true,
    subject_is_source: false,
    step_player: false,
    event_object: false,
    event_object_present: false,
    live: true,
    event_spell: false,
    source_attacked: false,
};

/// The printed generic mana, and what it is multiplied by.
enum Amount<'a> {
    Fixed(u32),
    Each(u32, &'a ir::Expr),
}

pub(super) fn lower(
    lowering: &mut Lowering,
    modifier: &ir::SpellCostModifier,
    condition: Option<&ir::Condition>,
) -> Lowered<ActivationCostAdjustment<Program>> {
    let (direction, amount, colored) = change(lowering, modifier)?;
    // A colored reduction is taken once, when its condition holds.
    if colored.is_some() && !matches!((condition, &amount), (Some(_), Amount::Fixed(_))) {
        return Err(lowering.refuse(TYPE, modifier, NodeCapability::Engine(GAP)));
    }
    let (program, count, per) = match (condition, amount) {
        (Some(condition), Amount::Fixed(per)) => {
            let program = lowering.field("condition", |lowering| {
                condition_frame::lower(lowering, condition, FRAME)
            })?;
            (program, ActivationCostCount::Condition, per)
        }
        (None, Amount::Each(per, value)) if of_target(value).is_some() => {
            // The count reads the chosen target. The program is not run.
            let (program, _) = lowering.field("amount", |lowering| {
                counted(lowering, &ir::Expr::Constant(0), "activation cost count")
            })?;
            let number = of_target(value).expect("guarded");
            (program, ActivationCostCount::OfTarget(number), per)
        }
        (None, Amount::Each(per, value)) => {
            let (program, register) = lowering.field("amount", |lowering| {
                counted(lowering, value, "activation cost count")
            })?;
            (program, ActivationCostCount::Register(register), per)
        }
        // A conditional count needs two programs. A fixed change without a
        // condition is part of the printed cost.
        (Some(_), Amount::Each(..)) | (None, Amount::Fixed(_)) => {
            return Err(lowering.refuse(
                TYPE,
                modifier,
                NodeCapability::Slot("activation cost amount"),
            ));
        }
    };
    Ok(ActivationCostAdjustment {
        program,
        count,
        per,
        colored,
        direction,
    })
}

/// A change to the mana of the cost (rules 118.7a to 118.7d): generic mana,
/// or a fixed reduction with colored mana. A floor, an alternative and an
/// optional payment are refused.
fn change<'a>(
    lowering: &mut Lowering,
    modifier: &'a ir::SpellCostModifier,
) -> Lowered<(
    ActivationCostDirection,
    Amount<'a>,
    Option<ColoredCostReduction>,
)> {
    let change = match modifier {
        ir::SpellCostModifier::Reduce {
            reductions,
            spill_into_generic,
        } => match reductions.as_slice() {
            [
                ir::ManaReduction {
                    color: None,
                    amount,
                },
            ] => scaled(amount).map(|amount| (ActivationCostDirection::Reduction, amount, None)),
            _ => super::rule_change::reduction_units(lowering, reductions, *spill_into_generic)?
                .map(|units| {
                    (
                        ActivationCostDirection::Reduction,
                        Amount::Fixed(units.generic),
                        units.colored,
                    )
                }),
        },
        ir::SpellCostModifier::Increase(cost) => {
            increase(cost).map(|amount| (ActivationCostDirection::Increase, amount, None))
        }
        ir::SpellCostModifier::Minimum(_)
        | ir::SpellCostModifier::Alternate { .. }
        | ir::SpellCostModifier::PayToReduce { .. }
        | ir::SpellCostModifier::Scaled { .. }
        | ir::SpellCostModifier::AlternateDuring { .. }
        | ir::SpellCostModifier::OptionalAdditional { .. } => None,
    };
    change.ok_or_else(|| lowering.refuse(TYPE, modifier, NodeCapability::Engine(GAP)))
}

/// "Where X is the power of the creature it targets": a number of the only
/// target of the ability.
fn of_target(value: &ir::Expr) -> Option<ActivationTargetNumber> {
    if let ir::Expr::CountCounters {
        kind: Some(kind),
        recipients,
        ..
    } = value
        && let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 })) =
            recipients.as_ref()
        && slot.0 == 0
    {
        return super::vocabulary::resolved_counter(kind).map(ActivationTargetNumber::Counters);
    }
    let ir::Expr::ObjectProperty {
        object: ir::ObjectRef::Target { slot, index: 0 },
        property,
        ..
    } = value
    else {
        return None;
    };
    if slot.0 != 0 {
        None
    } else if matches!(property, ir::Property::Power) {
        Some(ActivationTargetNumber::Power)
    } else {
        matches!(property, ir::Property::ColorCount).then_some(ActivationTargetNumber::ColorCount)
    }
}

/// A number, or a printed number multiplied by a value of the game.
fn scaled(amount: &ir::Expr) -> Option<Amount<'_>> {
    if let ir::Expr::Constant(value) = amount {
        return positive(*value).map(Amount::Fixed);
    }
    if let ir::Expr::Multiply(left, right) = amount {
        if let ir::Expr::Constant(per) = left.as_ref() {
            return positive(*per).map(|per| Amount::Each(per, right));
        }
        if let ir::Expr::Constant(per) = right.as_ref() {
            return positive(*per).map(|per| Amount::Each(per, left));
        }
    }
    Some(Amount::Each(1, amount))
}

/// "Costs {N} more", once or once for each of a counted value.
fn increase(cost: &ir::Cost) -> Option<Amount<'_>> {
    let [part] = cost.parts.as_slice() else {
        return None;
    };
    if let ir::CostPart::Repeated { part, times } = part {
        return generic(part).map(|per| Amount::Each(per, times));
    }
    generic(part).map(Amount::Fixed)
}

pub(super) fn generic(part: &ir::CostPart) -> Option<u32> {
    let ir::CostPart::Mana(symbols) = part else {
        return None;
    };
    let [ir::ManaSymbol::Generic(value)] = symbols.as_slice() else {
        return None;
    };
    (*value > 0).then_some(*value)
}

fn positive(value: i64) -> Option<u32> {
    u32::try_from(value).ok().filter(|value| *value > 0)
}

/// A read-only program of the source and the player that leaves `value` in a
/// register. The engine reads that register after the program returns.
pub(super) fn counted(
    lowering: &mut Lowering,
    value: &ir::Expr,
    slot: &'static str,
) -> Lowered<(Program, u16)> {
    let mut scope = Scope::default();
    scope.emitter.read_only();
    scope.bindings = Bindings::with_source();
    let source = scope.source_object();
    let controller = scope.controller();
    let register = values::lower_int(lowering, &mut scope, value)?;
    let program = scope.emitter.finish(ProgramKind::TriggerCondition);
    let expected = source.into_iter().chain([controller]).gather::<Vec<_>>();
    if program.parameters != expected
        || !program.captures.is_empty()
        || !program.operations.iter().all(reads_only)
    {
        return Err(lowering.refuse("Expr", value, NodeCapability::Slot(slot)));
    }
    Ok((program, register.index))
}
