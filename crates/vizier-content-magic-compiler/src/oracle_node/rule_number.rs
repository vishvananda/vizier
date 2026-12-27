//! "Creatures with power greater than this creature's power": a number that
//! a static rule compares with each candidate. The rule reads it from its
//! source or from the permanent that the source is attached to, each time it
//! tests a candidate (rules 509.1b and 613.11), so the program states the
//! reads and no value.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, QueryKind, Register, ValueType};

use super::bindings::{Scope, SourceBinding};
use super::context::Lowering;

/// `None` is every other expression, which keeps its owner.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    value: &ir::Expr,
) -> Option<Register> {
    if let Some(register) = source_stat(scope, value, lowering.affected_is_source) {
        return Some(register);
    }
    if scope.bindings.source != SourceBinding::Available {
        return None;
    }
    // Check purity in a scratch scope before emitting into the rule program.
    lowering.trial(|lowering| super::target_bound::counted(lowering, value))?;
    lowering.trial(|lowering| super::values::lower_int(lowering, scope, value))
}

fn source_stat(scope: &mut Scope, value: &ir::Expr, affected: bool) -> Option<Register> {
    let ir::Expr::ObjectProperty {
        object, property, ..
    } = value
    else {
        return None;
    };
    let kind = if matches!(property, ir::Property::Power) {
        QueryKind::ObjectPower
    } else if matches!(property, ir::Property::Toughness) {
        QueryKind::ObjectToughness
    } else {
        return None;
    };
    let host = matches!(
        object,
        ir::ObjectRef::AttachedTo(attachment)
            if matches!(attachment.as_ref(), ir::ObjectRef::Source)
    );
    let source = matches!(object, ir::ObjectRef::Source)
        || affected && matches!(object, ir::ObjectRef::Affected);
    if !host && !source {
        return None;
    }
    let mut read = scope.source_object()?;
    scope.emitter.require(Capability::StateQuery);
    if host {
        read = query(scope, QueryKind::AttachedObject, ValueType::Object, read);
    }
    Some(query(scope, kind, ValueType::Int, read))
}

fn query(scope: &mut Scope, kind: QueryKind, ty: ValueType, input: Register) -> Register {
    let out = scope.emitter.register(ty);
    scope.emitter.push(Operation::Query {
        out,
        kind,
        inputs: vec![input],
    });
    out
}
