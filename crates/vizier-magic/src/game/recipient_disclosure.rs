//! The card a recipient may learn from an object where it is now, or from its
//! retained information, by the rule the projection uses: the card is where
//! they can see it, and face up or face down but controlled or known by them.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::MagicEngine;
use crate::state::{KnowledgeMask, LastKnownState, ObjectState, RegionId};
use vizier_content_magic::CardDefId;
use vizier_core::{ObjectId, PlayerId};

impl MagicEngine {
    /// The object's card if this recipient sees it at its current location.
    pub(in crate::game) fn recipient_definition(
        &self,
        viewer: PlayerId,
        object: ObjectId,
    ) -> Option<CardDefId> {
        self.definition_among(viewer, object, false)
    }

    /// The object's card if this recipient sees it where it is apart from an
    /// in-flight decision's transient inspection.
    pub(in crate::game) fn retained_recipient_definition(
        &self,
        viewer: PlayerId,
        object: ObjectId,
    ) -> Option<CardDefId> {
        self.definition_among(viewer, object, true)
    }

    /// Visible definitions in physical region order, with their positions and
    /// object identities. Establish the retained visibility of the region once.
    pub(in crate::game) fn retained_region_definitions(
        &self,
        viewer: PlayerId,
        region: RegionId,
    ) -> impl Iterator<Item = (usize, ObjectId, CardDefId)> + '_ {
        let mut positions = self
            .active_game()
            .regions
            .get(region)
            .into_iter()
            .flat_map(|region| region.loose_objects.iter().copied())
            .enumerate();
        self.retained_region_objects(region, viewer)
            .into_iter()
            .filter_map(move |object| {
                // Retained objects are a subsequence in region order. Each
                // search resumes at the next slot, even for a hidden face.
                let (position, _) = positions.find(|(_, candidate)| *candidate == object)?;
                let state = self.rules_query().object(object)?;
                if state.is_token()
                    && self
                        .rules_query()
                        .active_game()
                        .regions
                        .get(region)
                        .is_some_and(|region| region.kind == crate::state::ZoneKind::Hand)
                {
                    return None;
                }
                let definition = self.visible_object_definition(viewer, state)?;
                Some((position, object, definition))
            })
    }

    fn definition_among(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        retained_only: bool,
    ) -> Option<CardDefId> {
        let query = self.rules_query();
        let state = query.object(object)?;
        let region = state.location.region;
        let visible = if retained_only {
            self.retained_region_objects(region, viewer)
        } else {
            self.visible_region_objects(region, viewer)
        };
        if !visible.contains(&object) {
            return None;
        }
        self.visible_object_definition(viewer, state)
    }

    fn visible_object_definition(
        &self,
        viewer: PlayerId,
        state: &ObjectState,
    ) -> Option<CardDefId> {
        let query = self.rules_query();
        let object = state.id;
        if state.representation.card_like()?.face.face_down.is_some()
            && !query
                .current_characteristics(object)
                .ok()
                .and_then(|characteristics| characteristics.controller)
                .is_some_and(|controller| self.viewer_controls_player(viewer, controller))
            && !self
                .recipient_object_knowledge(viewer, object)
                .contains(KnowledgeMask::DEFINITION)
        {
            return None;
        }
        self.card_definition(object)
    }

    /// The card this recipient saw in retained information. Complete object
    /// grants contribute to the captured visibility scope, but individual
    /// knowledge facts are not retained; face-down definitions still require
    /// control of the captured card.
    pub(in crate::game) fn retained_definition(
        &self,
        viewer: PlayerId,
        retained: &LastKnownState,
    ) -> Option<CardDefId> {
        self.recipient_retained_state(viewer, retained.id)?;
        let card = retained.object.representation.card_like()?;
        if card.face.face_down.is_some()
            && !retained
                .characteristics
                .controller
                .is_some_and(|controller| self.viewer_controls_player(viewer, controller))
        {
            return None;
        }
        card.card_definition()
    }
}
