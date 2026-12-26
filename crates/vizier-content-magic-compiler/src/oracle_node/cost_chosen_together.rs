//! "Discard three cards with different names": the objects of one activation
//! cost that are tested together (rule 601.2h).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::activation::NodeActivation;
use super::context::{Lowered, Lowering, NodeCapability};
use crate::CostObjectRelation as Relation;

/// The relation that the printed constraint states, when the payment reads it.
fn relation(constraints: &[ir::SelectionConstraint]) -> Option<Relation> {
    let [constraint] = constraints else {
        return None;
    };
    if matches!(constraint, ir::SelectionConstraint::DifferentNames) {
        return Some(Relation::DifferentNames);
    }
    let ir::SelectionConstraint::CommonProperty(property) = constraint else {
        return None;
    };
    if matches!(property, ir::DistinctProperty::Names) {
        Some(Relation::ShareName)
    } else if matches!(property, ir::DistinctProperty::Colors) {
        Some(Relation::ShareColor)
    } else if matches!(property, ir::DistinctProperty::CreatureTypes) {
        Some(Relation::ShareCreatureType)
    } else {
        None
    }
}

/// Whether the constraint of a part is a relation that the activation keeps.
/// The caller then lowers the part itself as an ordinary cost part. Only a
/// part that takes objects from the payer can be tested, and only an ordinary
/// activation keeps the relation.
pub(super) fn keeps(
    lowering: &mut Lowering,
    activation: &mut NodeActivation,
    part: &ir::CostPart,
    constraints: &[ir::SelectionConstraint],
    ordinary: bool,
) -> Lowered<bool> {
    let Some(relation) = relation(constraints) else {
        return Ok(false);
    };
    let takes_objects = matches!(
        part,
        ir::CostPart::Constrained { part, .. } if matches!(
            **part,
            ir::CostPart::ChangeTapState { tapped: true, .. }
                | ir::CostPart::Reveal { random: false, .. }
                | ir::CostPart::Discard { .. }
                | ir::CostPart::Sacrifice { .. }
        )
    );
    if !ordinary || !takes_objects || activation.chosen_cost_objects.replace(relation).is_some() {
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("a cost that constrains the chosen objects together"),
        ));
    }
    Ok(true)
}
