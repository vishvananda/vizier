//! "Those tokens": the objects that one instruction of this resolution created,
//! after replacement effects (608.2c, 614.1a). The creation proposal keeps them
//! as its result only when a later instruction reads them.

use oracle_ir_grammar::model::ir;
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, RegionKind, Register};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::objects::{self, Objects};
use super::super::receipt_value;

/// The printed power and toughness of a token definition, and which of them
/// the creating instruction gives instead.
pub(in crate::oracle_node) struct Size<'a> {
    pub printed: [i64; 2],
    pub given: [bool; 2],
    /// The expression of the given numbers.
    pub value: Option<&'a ir::Expr>,
    /// The expression of the toughness, where both numbers are given and
    /// the two differ.
    pub toughness: Option<&'a ir::Expr>,
}

pub(in crate::oracle_node) fn size<'a>(
    power: &'a ir::Expr,
    toughness: &'a ir::Expr,
) -> Option<Size<'a>> {
    let mut second = None;
    let (printed, given, value) = if let ir::Expr::Constant(power) = power {
        if let ir::Expr::Constant(toughness) = toughness {
            ([*power, *toughness], [false, false], None)
        } else {
            ([*power, 0], [false, true], Some(toughness))
        }
    } else if let ir::Expr::Constant(toughness) = toughness {
        ([0, *toughness], [true, false], Some(power))
    } else {
        if serde_json::to_value(power).ok()? != serde_json::to_value(toughness).ok()? {
            second = Some(toughness);
        }
        ([0, 0], [true, true], Some(power))
    };
    Some(Size {
        printed,
        given,
        value,
        toughness: second,
    })
}

/// Note the creation that the current instruction is about to emit.
pub(super) fn record(scope: &mut Scope, inputs: &[Register]) {
    if let Some(result) = scope.result {
        // Two creations under one result name no single set.
        scope
            .creations
            .entry(result)
            .and_modify(Vec::clear)
            .or_insert_with(|| inputs.to_vec());
    }
}

/// The set that `Created(receipt)` names. Refuses a creation of another
/// program, of a group or of a form that emits no proposal of its own.
pub(in crate::oracle_node) fn set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    named: &ir::ObjectSet,
    receipt: u32,
) -> Lowered<Objects> {
    if let Some(token) = receipt_value::token(lowering, scope, receipt) {
        // "That token" of a reflexive ability, which can have left.
        let (set, maximum) = Objects::One(token).into_set(scope);
        let present = objects::in_region(scope, set, maximum, RegionKind::Battlefield);
        return Ok(Objects::Set(present, maximum));
    }
    known(scope, receipt)
        .map(|out| Objects::Set(out, MAXIMUM_BOUNDED_ITEMS))
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectSet",
                named,
                NodeCapability::Engine("no record of the created tokens of this instruction"),
            )
        })
}

/// The register of that set, when this program can read it.
pub(in crate::oracle_node) fn known(scope: &mut Scope, receipt: u32) -> Option<Register> {
    // A creation in a branch, in a loop or of several proposals has no result
    // of its own. The objects that entered during it are its result.
    scope
        .creations
        .get(&receipt)
        .and_then(|creation| {
            scope
                .emitter
                .creation_receipt(creation)
                .or_else(|| {
                    // Only nested conditional blocks dominate this read. A loop,
                    // group or a sibling branch cannot supply its receipt here.
                    (scope.branch_blocks == scope.emitter.depth() && scope.loop_player.is_none())
                        .then(|| scope.emitter.enclosing_branch_creation_receipt(creation))
                        .flatten()
                })
                // A branch reads the creation of its own block.
                .or_else(|| {
                    scope
                        .loop_player
                        .is_none()
                        .then(|| scope.emitter.local_creation_receipt(creation))
                        .flatten()
                })
        })
        .or_else(|| {
            super::super::performed::created(scope, receipt)
                .then(|| super::super::performed::entries(scope, receipt))
                .flatten()
        })
        .or_else(|| super::super::performed::conjured(scope, receipt))
}

#[cfg(test)]
#[path = "created_tests.rs"]
mod tests;
