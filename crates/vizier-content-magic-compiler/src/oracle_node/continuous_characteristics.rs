//! The type-layer contributions of a resolving effect. The shared owner reads
//! the change, and each contribution keeps its own operands.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::ContributionKind;

use super::{Change, Emission};
use crate::CardTypeChangeMode as Mode;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::characteristic_changes::{self, Characteristic};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::subtype_change;

fn types(mask: u8, mode: Mode, subtype: Option<&str>) -> Option<Change> {
    Some(Change {
        kind: Emission::Contribution(ContributionKind::ChangeCardTypes),
        values: Vec::new(),
        constants: Some(subtype_change::operands(mask, mode, subtype)?.to_vec()),
    })
}

/// A resolved removal reads its supertype from a capture.
fn contribution(scope: &mut Scope, value: Characteristic) -> Option<Change> {
    match value {
        Characteristic::Types {
            mask,
            mode,
            subtype,
        } => types(mask, mode, subtype),
        // A resolved effect reads the choice once, as it is created (rule
        // 611.2c), and this contribution reads it live.
        Characteristic::SourceChoice { .. } => None,
        Characteristic::Supertype {
            supertype,
            added: true,
        } => Some(Change {
            kind: Emission::Contribution(ContributionKind::GrantSupertype),
            values: Vec::new(),
            constants: Some(vec![supertype.runtime_tag()]),
        }),
        Characteristic::Supertype {
            supertype,
            added: false,
        } => Some(Change {
            kind: Emission::Contribution(ContributionKind::RemoveSupertype),
            values: vec![scope.emitter.constant(supertype.runtime_tag())],
            constants: None,
        }),
    }
}

/// `None` for a change that another reader of the effect takes.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
) -> Option<Lowered<Vec<Change>>> {
    let contributions = if let ir::Change::SetCardTypes(types) = change {
        set_types(lowering, change, types, false)
    } else if let ir::Change::ReplaceCardTypes(types) = change {
        set_types(lowering, change, types, true)
    } else {
        characteristic_changes::lower(lowering, change)?
    };
    Some(contributions.and_then(|contributions| {
        contributions
            .into_iter()
            .map(|value| contribution(scope, value))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                lowering.refuse(
                    "Change",
                    change,
                    NodeCapability::Slot("characteristic subtype"),
                )
            })
    }))
}

/// A permanent that stops being a creature, land or other type keeps only the
/// subtypes of its new types (rule 205.1a).
fn set_types(
    lowering: &mut Lowering,
    change: &ir::Change,
    types: &[oracle_ir_grammar::model::mtg_types::CardType],
    exact: bool,
) -> Lowered<Vec<Characteristic>> {
    characteristic_changes::set_card_types(lowering, change, types, exact).map(|(mask, mode)| {
        vec![Characteristic::Types {
            mask,
            mode,
            subtype: None,
        }]
    })
}
