//! The bound of a numeric test in the shared predicate. A printed constant
//! stays in the atom. Each target reads its own controller's graveyard size.
//! For other expressions the owner of `ir::Expr` computes the instruction's
//! value once, before the selection. The atom reads it as an integer input
//! (rule 608.2h).
//!
//! A caller that performs the predicate in the program its scope emits
//! supplies that input (`filter::Reads::computed`). A target supplies the
//! announced X or a program that the engine reads at the choice
//! (`filter::Reads::target`, see `target_bound`). A trigger subject, a cost,
//! a static ability and a protection quality refuse it.
//!
//! Work: one walk of the expression, linear in its nodes.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_content_magic::StaticContributionValue;
use vizier_rules::{Program, Register};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::filter::Reads;
use super::{target_bound, values};

/// Count every card in the current candidate controller's graveyard.
/// A different player, object kind or card restriction changes the count.
pub(super) fn controller_graveyard_size(value: &ir::Expr) -> bool {
    let ir::Expr::CountObjects(objects) = value else {
        return false;
    };
    matches!(
        objects.as_ref(),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(candidate)),
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        } if matches!(candidate.as_ref(), ir::ObjectRef::Candidate)
    )
}

/// The right side of a comparison.
pub(super) enum Bound {
    Printed(i64),
    Computed(Register),
    /// The X that the ability announces, which a target reads.
    Announced,
    /// A read-only program of the source and its controller, which a target
    /// reads.
    Counted(Box<StaticContributionValue<Program>>),
    /// A number of the object of the event, which a target reads.
    EventObject(vizier_rules::ObjectNumber),
    /// The number that the creator of a reflexive ability captured, which a
    /// target reads as the amount of its event.
    Captured,
}

pub(super) fn bound(
    lowering: &mut Lowering,
    scope: &mut Scope,
    reads: Reads,
    test: &ir::NumberTest,
    value: &ir::Expr,
) -> Lowered<Bound> {
    if let ir::Expr::Constant(value) = value {
        return Ok(Bound::Printed(*value));
    }
    // In a static rule about its own source, the affected object is that
    // source.
    let mut candidate = NamesCandidate {
        found: false,
        affected_is_source: reads.rule_numbers && lowering.affected_is_source,
    };
    value.walk(&mut candidate);
    if candidate.found {
        return Err(lowering.field("value", |lowering| {
            lowering.refuse(
                "Expr",
                value,
                NodeCapability::Engine("no comparison of two numbers of one candidate"),
            )
        }));
    }
    if reads.rule_numbers
        && let Some(register) = super::rule_number::lower(lowering, scope, value)
    {
        return Ok(Bound::Computed(register));
    }
    if !reads.computed && reads.target {
        return target_bound::lower(lowering, scope, value);
    }
    if !reads.computed
        && reads.rule_bounds
        && let Some(value) = lowering.trial(|lowering| target_bound::counted(lowering, value))
    {
        return Ok(Bound::Counted(Box::new(value)));
    }
    if !reads.computed {
        return Err(lowering.refuse(
            "NumberTest",
            test,
            NodeCapability::Engine("computed bound in a filter that the engine evaluates alone"),
        ));
    }
    lowering
        .field("value", |lowering| {
            values::lower_int(lowering, scope, value)
        })
        .map(Bound::Computed)
}

/// Whether an expression names the object a filter tests, or an object that
/// only the surrounding row or characteristic change identifies. Such a value
/// differs from one candidate to the next.
struct NamesCandidate {
    found: bool,
    affected_is_source: bool,
}

impl Visitor for NamesCandidate {
    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.found |= matches!(object, ir::ObjectRef::Candidate | ir::ObjectRef::Scoped)
            || matches!(object, ir::ObjectRef::Affected) && !self.affected_is_source;
        !self.found
    }
}
