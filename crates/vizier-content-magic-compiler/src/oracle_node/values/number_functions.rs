//! The numbers that a pure function of other numbers states: a power, a
//! choice between two numbers by a condition, and a primality test.
//!
//! Work: constant, beside the lowering of the operands.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{IntegerFunction, Operation, Register, ValueType};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering};
use super::super::flow;
use super::{lower_int, nonnegative};

fn apply(scope: &mut Scope, function: IntegerFunction, inputs: Vec<Register>) -> Register {
    let out = scope.emitter.register(function.result_type());
    scope.emitter.push(Operation::IntegerFunction {
        out,
        function,
        inputs,
    });
    out
}

/// "2 to the Xth": an exponent below zero counts as zero (rule 107.1b).
pub(super) fn power(
    lowering: &mut Lowering,
    scope: &mut Scope,
    base: &ir::Expr,
    exponent: &ir::Expr,
) -> Lowered<Register> {
    let base = lowering.field("Exponentiate", |lowering| lower_int(lowering, scope, base));
    let exponent = lowering.field("Exponentiate", |lowering| {
        nonnegative(lowering, scope, exponent)
    });
    Ok(apply(scope, IntegerFunction::Power, vec![base?, exponent?]))
}

/// "Two of those instead": both numbers are read, and the condition selects
/// one of them as the instruction is carried out (rule 608.2h).
pub(super) fn conditional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Expr,
    otherwise: &ir::Expr,
) -> Lowered<Register> {
    let holds = lowering.field("condition", |lowering| {
        flow::lower_condition(lowering, scope, condition)
    });
    let then = lowering.field("then", |lowering| lower_int(lowering, scope, then));
    let otherwise = lowering.field("otherwise", |lowering| {
        lower_int(lowering, scope, otherwise)
    });
    let inputs = vec![holds?, then?, otherwise?];
    Ok(apply(scope, IntegerFunction::Choose, inputs))
}

/// Whether the number is prime.
pub(in crate::oracle_node) fn is_prime(
    lowering: &mut Lowering,
    scope: &mut Scope,
    value: &ir::Expr,
) -> Lowered<Register> {
    let value = lowering.field("IsPrime", |lowering| lower_int(lowering, scope, value))?;
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::IntegerFunction {
        out,
        function: IntegerFunction::IsPrime,
        inputs: vec![value],
    });
    Ok(out)
}
