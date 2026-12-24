//! Eligibility for a one-card search whose found card the activation binds,
//! following an activation payment. A search at its own instruction needs no
//! such check.
//!
//! The search owner establishes the selector and the move; this check joins
//! those facts to the payment and continuation contracts. Paid objects belong
//! to announcement, while the library answer belongs to resolution (602.2b,
//! 608.2c, 701.23b).

use oracle_ir_grammar::model::ir;
use vizier_content_magic::bound_library_move::Destination;
use vizier_rules::ValueType;

use super::super::frame::NodeBody;
use super::NodeActivation;

/// The frame may admit this combination only after the search owner has
/// lowered the entire body. No paid object is read by the resolution program.
pub(crate) fn eligible(activation: &NodeActivation, body: &NodeBody, source: &ir::Program) -> bool {
    use crate::{
        ActivationSourceDisposition as Disposition, AdditionalCostExtension as Extra,
        AdditionalCostSpec as Cost,
    };
    if !matches!(
        activation.source_disposition,
        Disposition::None | Disposition::Sacrifice
    ) || activation.additional_costs.len() > 1
        || !activation.additional_costs.iter().all(|cost| {
            matches!(
                cost,
                Cost::Sacrifice(_)
                    | Cost::Extension(
                        Extra::SacrificePermanents { count: 1, .. }
                            | Extra::DiscardChosenCard
                            | Extra::DiscardPermanentsOfType { count: 1, .. }
                    )
            )
        })
        || !body.targets.is_empty()
        || body.modes.is_some()
        || body.payment.is_some()
        || body.controller_sacrifice.is_some()
        || body.optional_resolution
        || body.scheduled.is_some()
        || body.uses_attached_object
    {
        return false;
    }
    if !search_instructions(source) {
        return false;
    }
    let program = &body.program;
    // The bound-set runtime accepts activated searches only without an
    // object payment. A sacrificed source does not occupy a choice slot.
    if body.preselected_library
        && !body.instruction_library_search
        && !body.single_library_search
        && activation.additional_costs.is_empty()
    {
        let Some(choice) = body.object_choice.as_deref() else {
            return false;
        };
        let [player, objects] = program.parameters.as_slice() else {
            return false;
        };
        return player.value_type == ValueType::Player
            && objects.value_type == ValueType::ObjectSet
            && program.captures.is_empty()
            && choice.minimum == 0
            && choice.maximum == 1
            && !choice.reveal
            && choice.source_player == crate::TriggerPlayer::AbilityController
            && choice.chooser == crate::TriggerPlayer::AbilityController
            && matches!(
                &choice.predicate,
                crate::TargetSpecPredicate::ZoneCards {
                    zone: crate::AbilityZone::Library,
                    ..
                } | crate::TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
                    zone: crate::AbilityZone::Library,
                    ..
                } | crate::TargetSpecPredicate::SourceControllerZoneCards {
                    zone: crate::AbilityZone::Library,
                    ..
                }
            );
    }
    if body.single_library_search && !body.instruction_library_search && !body.preselected_library {
        let Some(choice) = body.object_choice.as_deref() else {
            return false;
        };
        let [player, objects] = program.parameters.as_slice() else {
            return false;
        };
        let supported_reveal = (choice.reveal
            && matches!(
                &choice.predicate,
                crate::TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
                    zone: crate::AbilityZone::Library,
                    ..
                }
            ))
            || (!choice.reveal
                && matches!(&choice.predicate,
            crate::TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Library, card_types, required_supertypes, required_subtypes,
            } if card_types.as_slice() == [crate::PermanentType::Land]
                && required_supertypes.as_slice() == ["Basic"] && required_subtypes.is_empty()));
        return player.value_type == ValueType::Player
            && objects.value_type == ValueType::ObjectSet
            && program.captures.is_empty()
            && choice.minimum == 0
            && choice.maximum == 1
            && choice.source_player == crate::TriggerPlayer::AbilityController
            && choice.chooser == crate::TriggerPlayer::AbilityController
            && supported_reveal;
    }
    false
}

/// Check the search's individual operands and the uses of its bound result.
/// The search owner independently lowers the filter and destination to IR.
fn search_instructions(program: &ir::Program) -> bool {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::Search {
                    searcher: ir::PlayerRef::AbilityController,
                    library_owner: ir::PlayerRef::AbilityController,
                    top: None,
                    choices,
                    also,
                    either: false,
                    outside: false,
                },
        },
        tail @ ..,
    ] = program.instructions.as_slice()
    else {
        return false;
    };
    let [choice] = choices.as_slice() else {
        return false;
    };
    if !choice.constraints.is_empty()
        || !matches!(choice.count, ir::Count::UpTo(ir::Expr::Constant(1)))
        || !also.is_empty()
    {
        return false;
    }
    let (reveal, tail) = if let [
        ir::Instruction::Effect {
            operation: ir::Operation::Reveal { objects },
            ..
        },
        rest @ ..,
    ] = tail
    {
        if !matches!(objects, ir::ObjectSet::Selected(id) if id.0 == result.0) {
            return false;
        }
        (true, rest)
    } else {
        (false, tail)
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects,
                    destination,
                    qualifiers,
                },
            ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Shuffle {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    excluding: None,
                },
            ..
        },
    ] = tail
    else {
        return false;
    };
    if !matches!(objects, ir::ObjectSet::Selected(id) if id.0 == result.0) || !qualifiers.is_empty()
    {
        return false;
    }
    match super::super::search::selected_destination(destination) {
        Some(Destination::OwnersHand) => reveal,
        Some(Destination::Battlefield { .. }) => !reveal,
        Some(Destination::OwnersGraveyard | Destination::Exile) | None => false,
    }
}

#[cfg(test)]
#[path = "library_payment_tests.rs"]
mod tests;
