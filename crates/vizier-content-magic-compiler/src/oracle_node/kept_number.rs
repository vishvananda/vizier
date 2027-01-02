//! A delayed trigger that reads a number of a countered spell, as Mana Drain
//! and Mana Sculpt do. The spell is gone when the trigger resolves, so its
//! creator reads the number while it creates the trigger and the engine keeps
//! it with the trigger (rules 603.7c and 608.2h).
//!
//! Work: one walk of the created body.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{CaptureKind, CaptureSpec, Operation, Register, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};

/// A number of an announced target that leaves before a delayed body reads
/// it: its target slot and index, and which number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Kept {
    slot: u16,
    index: u16,
    number: Number,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Number {
    ManaValue,
    ManaSpent,
}

fn kept(expr: &ir::Expr) -> Option<Kept> {
    let (object, number) = if let ir::Expr::ObjectProperty {
        information: ir::Information::CurrentOrLastKnown,
        object,
        property: ir::Property::ManaValue,
    } = expr
    {
        (object, Number::ManaValue)
    } else if let ir::Expr::ManaSpent {
        object,
        filter: ir::SpentManaFilter {
            colors: None,
            snow: false,
        },
        aggregation: ir::SpentManaAggregation::Count,
    } = expr
    {
        (object, Number::ManaSpent)
    } else {
        return None;
    };
    let ir::ObjectRef::Target { slot, index } = object else {
        return None;
    };
    Some(Kept {
        slot: slot.0,
        index: *index,
        number,
    })
}

#[derive(Default)]
struct Read(Option<(Kept, ir::Expr)>);

impl Visitor for Read {
    fn expr(&mut self, expr: &ir::Expr) -> bool {
        if self.0.is_none() {
            self.0 = kept(expr).map(|kept| (kept, expr.clone()));
        }
        true
    }
}

/// When the body of the created ability reads such a number of a spell that
/// the creator targets, read it in the creator and keep it for the ability.
pub(super) fn keep(
    lowering: &mut Lowering,
    scope: &mut Scope,
    created: &ir::Ability,
) -> Lowered<Option<Kept>> {
    let ir::Ability::Triggered {
        event: ir::EventSpec::Turn { .. },
        body,
        ..
    } = created
    else {
        return Ok(None);
    };
    let mut read = Read::default();
    body.walk(&mut read);
    let Some((kept, expr)) = read.0 else {
        return Ok(None);
    };
    if !scope
        .bindings
        .target(kept.slot, kept.index)
        .is_some_and(|target| scope.bindings.spell_targets.contains(&target.register))
    {
        return Ok(None);
    }
    let value = super::values::lower_int(lowering, scope, &expr)?;
    let tag = vizier_rules::SCHEDULED_REFERENCE_CAPTURE;
    if !scope.emitter.capture_available(tag) {
        let gap = NodeCapability::Engine("second delayed capture");
        return Err(lowering.refuse("Ability", created, gap));
    }
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: tag,
        value,
    });
    Ok(Some(kept))
}

/// The parameter for the kept number, in the body of the created ability.
pub(super) fn read(lowering: &Lowering, scope: &mut Scope, expr: &ir::Expr) -> Option<Register> {
    let read = kept(expr)?;
    if lowering.kept_number != Some(read) {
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
