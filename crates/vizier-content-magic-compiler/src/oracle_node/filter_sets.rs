//! Facts that compare the candidate with other objects: membership of a set
//! that the program computes, the greatest or least value among a set, and
//! what is attached to what.
//!
//! Work: a set and an extreme value are computed once, before the selection
//! that asks about them.

use oracle_ir_grammar::model::ir;
use vizier_rules::{IntegerComparison, ObjectPredicate};

use super::{Input, Inputs};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{aggregate, objects};

/// "One of them", "destroy all other creatures": membership of a set that an
/// earlier instruction or a description names.
pub(super) fn member(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    set: &ir::ObjectSet,
) -> Lowered<ObjectPredicate> {
    computed(lowering, inputs, filter)?;
    let set = lowering.field("InSet", |lowering| {
        objects::counted_set(lowering, scope, set)
    })?;
    Ok(ObjectPredicate::InSet {
        input: inputs.index(Input::Register(set)),
    })
}

/// "The creature with the greatest power among ...": a member of the set
/// whose value is the extreme value of the set. Each tied object matches.
pub(super) fn extreme(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    (among, property, highest): (&ir::ObjectSet, &ir::Property, bool),
) -> Lowered<ObjectPredicate> {
    if !inputs.reads.computed {
        let extreme = (among, property, highest);
        return super::present::extreme(lowering, scope, inputs, filter, extreme);
    }
    let number = lowering.field("property", |lowering| {
        super::property_number(lowering, property)
    })?;
    let set = lowering.field("among", |lowering| {
        objects::counted_set(lowering, scope, among)
    })?;
    let aggregation = if highest {
        ir::Aggregation::Maximum
    } else {
        ir::Aggregation::Minimum
    };
    let bound = lowering.field("among", |lowering| {
        aggregate::lower(lowering, scope, among, property, &aggregation)
    })?;
    Ok(ObjectPredicate::All(vec![
        ObjectPredicate::InSet {
            input: inputs.index(Input::Register(set)),
        },
        ObjectPredicate::CompareInput {
            number,
            comparison: IntegerComparison::Equal,
            input: inputs.index(Input::Register(bound)),
        },
    ]))
}

/// "Enchanted by an Aura you control": the test is asked of each permanent
/// attached to the candidate.
pub(super) fn has_attached(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    test: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    present(lowering, inputs, filter)?;
    // The test reads an attached permanent. No zone, arrival or card fact
    // of the candidate can come through it.
    let conjunctive = std::mem::replace(&mut inputs.conjunctive, false);
    let arrivals = std::mem::replace(&mut inputs.reads.arrivals, false);
    let card_subtypes = std::mem::replace(&mut inputs.reads.card_subtypes, false);
    let lowered = lowering.field("HasAttached", |lowering| {
        super::lower(lowering, scope, inputs, test)
    });
    inputs.conjunctive = conjunctive;
    inputs.reads.arrivals = arrivals;
    inputs.reads.card_subtypes = card_subtypes;
    let Some(test) = lowered? else {
        return super::lacks(lowering, filter, "permanent that any permanent attaches to");
    };
    Ok(ObjectPredicate::HasAttached(Box::new(test)))
}

/// "Curses attached to you".
pub(super) fn attached_to_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    player: &ir::PlayerRef,
) -> Lowered<ObjectPredicate> {
    present(lowering, inputs, filter)?;
    let input = inputs.player(lowering, scope, player)?;
    Ok(ObjectPredicate::AttachedToPlayer { input })
}

fn computed(lowering: &mut Lowering, inputs: &Inputs, filter: &ir::ObjectFilter) -> Lowered<()> {
    if inputs.reads.computed {
        Ok(())
    } else {
        Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine(super::shares::SET_AT_ANNOUNCEMENT),
        ))
    }
}

/// An attachment is read as it is now.
fn present(lowering: &mut Lowering, inputs: &Inputs, filter: &ir::ObjectFilter) -> Lowered<()> {
    if inputs.reads.computed || inputs.present || inputs.reads.attached {
        Ok(())
    } else {
        super::lacks(lowering, filter, "attachments of a departed object")
    }
}
