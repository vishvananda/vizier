//! What one earlier damage instruction did, for a later part of the same
//! resolution (rules 120.10 and 608.2c): the permanents that it dealt damage
//! and their excess damage. The damage proposal then returns its result.
//!
//! Work: each read visits the recipients of one instruction. No read scans a
//! zone or the history.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, Register, SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Mark;
use super::objects::{self, Objects};
use super::receipt;

const GAP: NodeCapability = NodeCapability::Engine("damage result of this damage instruction");

/// The damage instruction that a filter names, and the rest of the filter.
pub(super) fn dealt(filter: &ir::ObjectFilter) -> Option<(u32, ir::ObjectFilter)> {
    if let ir::ObjectFilter::DamagedBy(result) = filter {
        return Some((result.0, ir::ObjectFilter::Any));
    }
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return None;
    };
    let (index, result) = parts.iter().enumerate().find_map(|(index, part)| {
        if let ir::ObjectFilter::DamagedBy(result) = part {
            Some((index, result.0))
        } else {
            None
        }
    })?;
    let mut rest = parts.clone();
    rest.remove(index);
    let rest = if rest.len() == 1 {
        rest.remove(0)
    } else {
        ir::ObjectFilter::AllOf(rest)
    };
    Some((result, rest))
}

/// The result of the instruction and the objects that it dealt damage.
fn read(scope: &mut Scope, result: u32) -> Option<(Register, Register)> {
    let dealt = receipt::damage(scope, result)?;
    let damaged = damaged_by(scope, dealt);
    Some((dealt, damaged))
}

/// The objects that the instruction of `result` dealt damage, when it is one
/// proposal.
pub(super) fn damaged(scope: &mut Scope, result: u32) -> Option<Register> {
    read(scope, result).map(|(_, damaged)| damaged)
}

/// The excess damage of the one damage proposal that the program states after
/// `mark`, for an instruction whose result no other instruction can name.
pub(super) fn excess_since(scope: &mut Scope, mark: Mark) -> Option<Register> {
    let proposal = {
        let mut made = scope.emitter.emitted_since(mark)?.filter(|made| {
            matches!(
                made,
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    ..
                }
            )
        });
        let (Some(proposal), None) = (made.next(), made.next()) else {
            return None;
        };
        proposal.clone()
    };
    let (dealt, _) = scope.emitter.damage_result(&proposal)?;
    let damaged = damaged_by(scope, dealt);
    Some(excess_among(scope, dealt, damaged))
}

fn damaged_by(scope: &mut Scope, dealt: Register) -> Register {
    let damaged = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: damaged,
        selector: SelectorKind::ObjectsDealtDamage,
        inputs: vec![dealt],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    damaged
}

fn excess_among(scope: &mut Scope, dealt: Register, damaged: Register) -> Register {
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ExcessDamageDealt,
        inputs: vec![dealt, damaged],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// The excess damage that the instruction of `result` dealt to the objects
/// that `to` describes.
pub(super) fn excess(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    result: u32,
    to: &ir::ObjectFilter,
) -> Lowered<Register> {
    let (dealt, mut damaged) =
        read(scope, result).ok_or_else(|| lowering.refuse("Expr", expr, GAP))?;
    if !matches!(to, ir::ObjectFilter::Any) {
        let described = ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::DamagedBy(ir::ResultId(result)),
                to.clone(),
            ]),
        };
        let Objects::Set(set, _) = lowering.field("to", |lowering| {
            objects::lower_objects(lowering, scope, &described)
        })?
        else {
            return Err(lowering.refuse("Expr", expr, GAP));
        };
        damaged = set;
    }
    Ok(excess_among(scope, dealt, damaged))
}
