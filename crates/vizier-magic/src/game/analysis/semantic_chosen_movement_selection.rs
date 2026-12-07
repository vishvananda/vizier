//! A land chosen for a return is public even after it enters a private hand.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::MagicEngine;
use crate::state::{ObjectReference, ObjectRole, StackAbilityState, VisibilityScope, ZoneKind};
use vizier_content_magic::{TargetPredicate, TriggerPlayer};

pub(super) fn public_selection(engine: &MagicEngine, ability: &StackAbilityState) -> bool {
    let Some(object) = engine.active_flow().stack.live_resolving() else {
        return false;
    };
    let query = engine.rules_query();
    let exact = query
        .resolution_object(object)
        .is_some_and(|state| match &state.role {
            ObjectRole::StackAbility(actual) => actual.as_ref() == ability,
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::Spell(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => false,
        });
    let Some(definition) = engine.pack.catalog().ability(ability.definition) else {
        return false;
    };
    let Some(program) = engine.pack.catalog().program(ability.program) else {
        return false;
    };
    let Some(land) = engine.pack.catalog().registries.card_types.id_for("Land") else {
        return false;
    };
    let Some(choice) = definition.resolution_object_choice.as_deref() else {
        return false;
    };
    let [selected] = ability.choices.ordered_objects.as_slice() else {
        return false;
    };
    if !exact
        || vizier_content_magic::land_entry_return::decode(program).is_none()
        || choice.predicate != TargetPredicate::SourceControllerPermanentTypes(vec![land])
        || choice.minimum != 1
        || choice.maximum != 1
        || choice.reveal
        || choice.source_player != TriggerPlayer::AbilityController
        || choice.chooser != TriggerPlayer::AbilityController
    {
        return false;
    }
    match query.information_reference(selected) {
        Some(ObjectReference::LastKnown(id)) => query.last_known(id).is_some_and(|snapshot| {
            snapshot.visibility == VisibilityScope::Public
                && snapshot.object.location == engine.location(ZoneKind::Battlefield, None)
                && snapshot
                    .characteristics
                    .type_line
                    .card_types
                    .contains(&land)
                && snapshot.characteristics.controller == Some(ability.controller)
        }),
        Some(ObjectReference::Live(_)) | None => false,
    }
}
