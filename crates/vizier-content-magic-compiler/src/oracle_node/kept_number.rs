//! A created ability that reads a number of its creator: the mana value of a
//! countered spell, as Mana Drain does, or how many cards an earlier
//! instruction moved. The spell is gone and the instruction is done when the
//! ability resolves, so the creator reads the number while it creates the
//! ability, and the engine keeps it with the ability (rules 603.7c and
//! 608.2h).
//!
//! Work: one walk of the created body, and one comparison for each number that
//! the body reads.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{CaptureKind, CaptureSpec, KEPT_NUMBER_CAPTURE, Operation, Register, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability, same_ir};

/// The number, as the body of the created ability states it.
#[derive(Clone, Debug)]
pub(super) struct Kept(ir::Expr);

/// The target of the creator whose number leaves with it.
fn target(expr: &ir::Expr) -> Option<(u16, u16)> {
    let object = if let ir::Expr::ObjectProperty {
        information: ir::Information::CurrentOrLastKnown,
        object,
        property: ir::Property::ManaValue,
    } = expr
    {
        object
    } else if let ir::Expr::ManaSpent {
        object,
        filter: ir::SpentManaFilter {
            colors: None,
            snow: false,
        },
        aggregation: ir::SpentManaAggregation::Count,
    } = expr
    {
        object
    } else {
        return None;
    };
    let ir::ObjectRef::Target { slot, index } = object else {
        return None;
    };
    Some((slot.0, *index))
}

/// What the words of a count name.
#[derive(Default)]
struct Counted {
    moved: BTreeSet<u32>,
    /// Something that is not one of the moved objects.
    other: bool,
}

impl Visitor for Counted {
    fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
        if let ir::ObjectSet::Transition { result, .. }
        | ir::ObjectSet::TransitionWhere { result, .. } = set
        {
            self.moved.insert(result.0);
        } else {
            self.other |= !matches!(set, ir::ObjectSet::Matching { .. });
        }
        true
    }

    fn object_ref(&mut self, _: &ir::ObjectRef) -> bool {
        self.other = true;
        true
    }

    fn player_ref(&mut self, _: &ir::PlayerRef) -> bool {
        self.other = true;
        true
    }

    fn expr(&mut self, expr: &ir::Expr) -> bool {
        self.other |= !matches!(expr, ir::Expr::CountObjects(_) | ir::Expr::Constant(_));
        true
    }
}

#[derive(Default)]
struct Read {
    numbers: Vec<ir::Expr>,
    /// The instructions of the body itself.
    own: BTreeSet<u32>,
}

impl Visitor for Read {
    fn instruction(&mut self, instruction: &ir::Instruction) -> bool {
        if let ir::Instruction::Effect { result, .. } = instruction {
            self.own.insert(result.0);
        }
        true
    }

    fn expr(&mut self, expr: &ir::Expr) -> bool {
        let number = target(expr).is_some() || {
            let mut counted = Counted::default();
            if matches!(expr, ir::Expr::CountObjects(_)) {
                expr.walk(&mut counted);
            }
            !counted.moved.is_empty() && !counted.other
        };
        if number && !self.numbers.iter().any(|known| same_ir(known, expr)) {
            self.numbers.push(expr.clone());
        }
        true
    }
}

/// When the body of the created ability reads such a number, read it in the
/// creator and keep it for the ability.
pub(super) fn keep(
    lowering: &mut Lowering,
    scope: &mut Scope,
    created: &ir::Ability,
) -> Lowered<Option<Kept>> {
    let ir::Ability::Triggered { body, .. } = created else {
        return Ok(None);
    };
    let mut read = Read::default();
    body.walk(&mut read);
    let counts = |expr: &ir::Expr| {
        let mut counted = Counted::default();
        expr.walk(&mut counted);
        counted.moved.is_disjoint(&read.own)
    };
    let announced = |(slot, index)| {
        scope
            .bindings
            .target(slot, index)
            .is_some_and(|target| scope.bindings.spell_targets.contains(&target.register))
    };
    let mut kept = read.numbers.iter().filter(|expr| match target(expr) {
        Some(target) => announced(target),
        None => counts(expr),
    });
    let Some(expr) = kept.next() else {
        return Ok(None);
    };
    let tag = KEPT_NUMBER_CAPTURE;
    if kept.next().is_some() || !scope.emitter.capture_available(tag) {
        let gap = NodeCapability::Engine("second delayed capture");
        return Err(lowering.refuse("Ability", created, gap));
    }
    let value = super::values::lower_int(lowering, scope, expr)?;
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: tag,
        value,
    });
    Ok(Some(Kept(expr.clone())))
}

/// The parameter for the kept number, in the body of the created ability.
pub(super) fn read(lowering: &Lowering, scope: &mut Scope, expr: &ir::Expr) -> Option<Register> {
    if !matches!(
        expr,
        ir::Expr::ObjectProperty { .. } | ir::Expr::ManaSpent { .. } | ir::Expr::CountObjects(_)
    ) || !lowering
        .kept_number
        .as_ref()
        .is_some_and(|kept| same_ir(&kept.0, expr))
    {
        return None;
    }
    Some(
        *scope
            .kept_number
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Int)),
    )
}

/// Bind the one outer count read by a delayed body to a new parameter.
/// Keep the number at registration, never the objects now in a private zone.
pub(super) fn hand_count(creator: &mut Scope, later: &mut Scope, body: &ir::Program) -> bool {
    #[derive(Default)]
    struct Uses(Vec<u32>);

    impl Visitor for Uses {
        fn expr(&mut self, expr: &ir::Expr) -> bool {
            if let ir::Expr::BoundValue(result) = expr {
                self.0.push(result.0);
            }
            true
        }
    }

    if creator.bound_numbers.is_empty() || !creator.emitter.at_root() {
        return false;
    }
    let Some(count) =
        vizier_content_magic::scheduled_count::hand_count(creator.emitter.current_block())
    else {
        return false;
    };
    let mut uses = Uses::default();
    body.walk(&mut uses);
    let [result] = uses.0.as_slice() else {
        return false;
    };
    let tag = vizier_rules::SCHEDULED_REFERENCE_CAPTURE;
    if !creator.emitter.capture_available(tag)
        || !creator
            .bound_numbers
            .iter()
            .any(|binding| binding.result == *result && binding.value == count && !binding.signed)
    {
        return false;
    }
    creator.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    });
    creator.emitter.push(Operation::Capture {
        capture_tag: tag,
        value: count,
    });
    later.bound_numbers.push(super::bindings::BoundNumber {
        result: *result,
        value: later.emitter.parameter(ValueType::Int),
        signed: false,
        revealed: None,
    });
    true
}
