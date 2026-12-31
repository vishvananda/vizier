use std::borrow::Cow;

use super::{MagicEngine, PlayerId, ViewerProjection};
use crate::VisibleStackObjectKind;
use crate::state::{
    CurrentCharacteristics, LastKnownId, LastKnownState, ObjectReference, ObjectState,
    StackAbilityKind, StackAbilityState, VisibilityScope,
};

pub(in crate::game) struct StackAbilitySource<'a> {
    pub state: &'a ObjectState,
    pub characteristics: Cow<'a, CurrentCharacteristics>,
    pub handle: Option<u64>,
}

#[path = "projection_discard_source.rs"]
mod discarded_source;

#[path = "projection_discard_cost.rs"]
mod discarded_cost;

#[path = "projection_discard_trigger.rs"]
mod discarded_trigger;

#[path = "projection_forecast_source.rs"]
mod forecast_source;

impl MagicEngine {
    pub(in crate::game) fn public_emblem_source(
        &self,
        viewer: PlayerId,
        reference: &ObjectReference,
    ) -> Option<(vizier_core::ObjectId, vizier_content_magic::CardDefId)> {
        let ObjectReference::Live(object) = *reference else {
            return None;
        };
        let query = self.rules_query();
        let entry = query.object(object)?;
        let definition = crate::state::emblem::object_template(&self.pack, entry)?;
        self.visible_region_objects_cow(entry.location.region, viewer)
            .contains(&object)
            .then_some((object, definition))
    }

    /// Checks the retained visibility scope. A face-down result still needs
    /// recipient redaction before any card fields leave the engine.
    pub(in crate::game) fn recipient_retained_state(
        &self,
        viewer: PlayerId,
        id: LastKnownId,
    ) -> Option<&LastKnownState> {
        let query = self.rules_query();
        query.player(viewer)?;
        let snapshot = query.last_known(id)?;
        let visible = match &snapshot.visibility {
            VisibilityScope::Public => true,
            VisibilityScope::Players(players) => players
                .iter()
                .any(|player| self.viewer_controls_player(viewer, *player)),
            VisibilityScope::Private => false,
        };
        (visible || self.public_announced_discard_snapshot(id)).then_some(snapshot)
    }

    pub(in crate::game) fn stack_ability_source(
        &self,
        viewer: PlayerId,
        reference: &ObjectReference,
        projection: &mut ViewerProjection,
    ) -> Option<StackAbilitySource<'_>> {
        let query = self.rules_query();
        query.player(viewer)?;
        let source = match reference {
            ObjectReference::Live(object) => {
                let state = query.object(*object)?;
                let region = query.active_game().regions.get(state.location.region)?;
                if state.location.container.is_some()
                    || !self
                        .visible_region_objects_cow(region.id, viewer)
                        .contains(object)
                {
                    return None;
                }
                StackAbilitySource {
                    state,
                    characteristics: Cow::Owned(query.current_characteristics(*object).ok()?),
                    handle: Some(projection.handle(*object)),
                }
            }
            ObjectReference::LastKnown(id) => {
                let snapshot = self.recipient_retained_state(viewer, *id)?;
                StackAbilitySource {
                    state: &snapshot.object,
                    characteristics: Cow::Borrowed(&snapshot.characteristics),
                    handle: None,
                }
            }
        };
        // An ability does not reveal a face-down source's printed identity.
        if source
            .state
            .representation
            .card_like()?
            .face
            .face_down
            .is_some()
        {
            return None;
        }
        Some(source)
    }
}

pub(super) fn object_kind(ability: Option<&StackAbilityState>) -> VisibleStackObjectKind {
    match ability.map(|ability| ability.kind) {
        None => VisibleStackObjectKind::Spell,
        Some(StackAbilityKind::Activated) => VisibleStackObjectKind::ActivatedAbility,
        Some(StackAbilityKind::Triggered { .. }) => VisibleStackObjectKind::TriggeredAbility,
        Some(StackAbilityKind::ReflexiveTriggered { .. }) => {
            VisibleStackObjectKind::ReflexiveTriggeredAbility
        }
    }
}

#[cfg(test)]
#[path = "projection_discard_source_tests.rs"]
mod discard_source_tests;
