//! Context-sensitive gift target domains use the ordinary typed target matcher.
use super::{RulesQuery, TargetingContext, target_matches_with_context};
use crate::state::{GameInt, ObjectReference, TargetRef, VariableId};
use std::collections::BTreeMap;
use vizier_content_magic::TargetPredicate;
use vizier_core::PlayerId;

pub(super) fn matches(
    engine: RulesQuery<'_>,
    predicate: &TargetPredicate,
    controller: PlayerId,
    source: &ObjectReference,
    variables: Option<&BTreeMap<VariableId, GameInt>>,
    target: &TargetRef,
    context: TargetingContext,
) -> Option<bool> {
    let effective = match predicate {
        TargetPredicate::OpponentPermanentTypes(types) => {
            let TargetRef::Object(object) = target else {
                return Some(false);
            };
            if !engine
                .controller(*object)
                .is_some_and(|other| engine.players_are_opponents(controller, other))
            {
                return Some(false);
            }
            TargetPredicate::PermanentTypes(types.clone())
        }
        TargetPredicate::GiftConditionalSpellTypes(types) => {
            if context.gift_promised {
                TargetPredicate::Spell
            } else {
                TargetPredicate::SpellTypes(types.clone())
            }
        }
        _ => return None,
    };
    Some(target_matches_with_context(
        engine, &effective, controller, source, variables, target, context,
    ))
}
