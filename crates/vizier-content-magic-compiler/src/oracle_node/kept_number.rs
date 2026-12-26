//! A delayed trigger that reads the mana value of a countered spell, as
//! Mana Drain does. The spell is gone when the trigger resolves, so its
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

/// The target slot and index whose mana value `expr` reads.
fn target_mana_value(expr: &ir::Expr) -> Option<(u16, u16)> {
    if let ir::Expr::ObjectProperty {
        information: ir::Information::CurrentOrLastKnown,
        object: ir::ObjectRef::Target { slot, index },
        property: ir::Property::ManaValue,
    } = expr
    {
        Some((slot.0, *index))
    } else {
        None
    }
}

#[derive(Default)]
struct Read(Option<(u16, u16)>);

impl Visitor for Read {
    fn expr(&mut self, expr: &ir::Expr) -> bool {
        self.0 = self.0.or_else(|| target_mana_value(expr));
        true
    }
}

/// When the body of the created ability reads the mana value of a spell that
/// the creator targets, read it in the creator and keep it for the ability.
pub(super) fn keep(
    lowering: &mut Lowering,
    scope: &mut Scope,
    created: &ir::Ability,
) -> Lowered<Option<(u16, u16)>> {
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
    let Some((slot, index)) = read.0 else {
        return Ok(None);
    };
    if !scope
        .bindings
        .target(slot, index)
        .is_some_and(|target| scope.bindings.spell_targets.contains(&target.register))
    {
        return Ok(None);
    }
    let expr = ir::Expr::ObjectProperty {
        information: ir::Information::CurrentOrLastKnown,
        object: ir::ObjectRef::Target {
            slot: ir::TargetSlot(slot),
            index,
        },
        property: ir::Property::ManaValue,
    };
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
    Ok(Some((slot, index)))
}

/// The parameter for the kept number, in the body of the created ability.
pub(super) fn read(lowering: &Lowering, scope: &mut Scope, expr: &ir::Expr) -> Option<Register> {
    let kept = lowering.kept_mana_value?;
    if target_mana_value(expr) != Some(kept) {
        return None;
    }
    Some(
        *scope
            .kept_number
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Int)),
    )
}
