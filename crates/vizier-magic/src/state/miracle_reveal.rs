//! The revealed card stays public only while its exact linked trigger waits or resolves.
use super::{MagicState, ObjectReference, ObjectRole, PendingTriggerOrigin, ZoneKind};
use vizier_content_magic::AbilityDefId;
pub(super) fn active(state: &MagicState, source: &ObjectReference, ability: AbilityDefId) -> bool {
    let ObjectReference::Live(card) = source else {
        return false;
    };
    let Some(object) = state.objects().get(*card) else {
        return false;
    };
    let query = state.instances.get(object.game);
    let Some(game) = query else {
        return false;
    };
    if game
        .regions
        .get(object.location.region)
        .is_none_or(|region| region.kind != ZoneKind::Hand)
    {
        return false;
    }
    // The card is the source of its own miracle trigger, or the card that a
    // linked ability of a permanent saw and captured (rule 701.20a).
    let shown = crate::state::TypedValue::Object(source.clone());
    game.flows.iter().any(|(_,flow)| flow.pending_triggers.iter().any(|trigger|
        matches!(&trigger.origin, PendingTriggerOrigin::Card { ability: definition, source: origin, .. }
            if *definition == ability && (origin == source || trigger.captured.contains(&shown)))))
        || state.objects().iter().any(|(_,object)| matches!(&object.role,
            ObjectRole::StackAbility(stack) if stack.definition == ability
                && (stack.source == *source || stack.captured.contains(&shown))))
}
