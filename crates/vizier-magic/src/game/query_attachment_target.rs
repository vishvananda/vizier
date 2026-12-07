use vizier_content_magic::{CardTypeId, SubtypeId, TargetControllerRelation};
use vizier_core::ObjectId;

use super::RulesQuery;
use crate::state::ObjectRole;

pub(super) fn predicate_matches(
    engine: RulesQuery<'_>,
    predicate: &vizier_content_magic::TargetPredicate,
    object: ObjectId,
    source_controller: vizier_core::PlayerId,
) -> bool {
    match predicate {
        vizier_content_magic::TargetPredicate::PermanentAttachedToTypes {
            required_subtypes,
            attached_to_types,
        } => matches_with_controller(
            engine,
            object,
            required_subtypes,
            attached_to_types,
            TargetControllerRelation::Any,
            None,
        ),
        vizier_content_magic::TargetPredicate::PermanentAttachedToTypesByController {
            required_subtypes,
            attached_to_types,
            controller,
        } => matches_with_controller(
            engine,
            object,
            required_subtypes,
            attached_to_types,
            *controller,
            Some(source_controller),
        ),
        _ => unreachable!("called only for attachment target predicates"),
    }
}

pub(super) fn matches_with_controller(
    engine: RulesQuery<'_>,
    object: ObjectId,
    required_subtypes: &[SubtypeId],
    attached_to_types: &[CardTypeId],
    controller: TargetControllerRelation,
    source_controller: Option<vizier_core::PlayerId>,
) -> bool {
    if !engine
        .object(object)
        .is_some_and(|state| matches!(state.role, ObjectRole::Permanent(_)))
        || !engine.current_characteristics(object).is_ok_and(|current| {
            required_subtypes
                .iter()
                .any(|subtype| current.type_line.subtypes.contains(subtype))
        })
    {
        return false;
    }
    engine.attached_object(object).is_some_and(|attached| {
        let controller_matches = match controller {
            TargetControllerRelation::Any => true,
            TargetControllerRelation::SourceController => {
                source_controller.is_some_and(|source_controller| {
                    engine.controller(attached) == Some(source_controller)
                })
            }
            TargetControllerRelation::OpponentOfSourceController => {
                source_controller.is_some_and(|source_controller| {
                    engine.controller(attached).is_some_and(|controller| {
                        engine.players_are_opponents(source_controller, controller)
                    })
                })
            }
            TargetControllerRelation::NotSourceController => {
                super::target_helpers::different_controller(engine, attached, source_controller)
            }
            TargetControllerRelation::ControllerControlsBasicLand(_) => false,
        };
        controller_matches
            && engine
                .current_characteristics(attached)
                .is_ok_and(|current| {
                    attached_to_types
                        .iter()
                        .any(|card_type| current.type_line.card_types.contains(card_type))
                })
    })
}

/// The common predicate for targets and untargeted sacrifice candidates.
/// Callers bind the attachment in their own source/observation context.
pub(in crate::game) fn permanent_types_other_than_attached(
    query: RulesQuery<'_>,
    card_types: &[CardTypeId],
    attached: Option<ObjectId>,
    candidate: ObjectId,
) -> bool {
    super::permanent_type_matches(query, candidate, card_types) && attached != Some(candidate)
}
