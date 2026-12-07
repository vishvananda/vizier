//! A publicly announced discard-source activation reveals that source card,
//! without linking its former private hand identity to another incarnation.
use super::MagicEngine;
use crate::state::MagicCost as _;
use crate::state::{
    LastKnownId, LastKnownState, ObjectReference, ObjectRole, RegionScope, StackAbilityKind,
    ZoneKind,
};
use vizier_content_magic::{AbilityZone, ActivationSourceDisposition};

impl MagicEngine {
    pub(in crate::game) fn public_discard_source_snapshot(&self, id: LastKnownId) -> bool {
        let query = self.rules_query();
        let Some(snapshot) = self.printed_hand_snapshot(id) else {
            return false;
        };
        let announced = |state: &crate::state::ObjectState| {
            let ObjectRole::StackAbility(ability) = &state.role else {
                return false;
            };
            ability.kind == StackAbilityKind::Activated
                && ability.source == ObjectReference::LastKnown(id)
                && ability.controller == snapshot.effective_owner
                && snapshot
                    .characteristics
                    .abilities
                    .contains(&ability.definition)
                && self
                    .pack
                    .catalog()
                    .ability(ability.definition)
                    .is_some_and(|definition| {
                        definition.active_zones.zones.contains(&AbilityZone::Hand)
                            && definition.activation.as_ref().is_some_and(|activation| {
                                activation.source_disposition
                                    == ActivationSourceDisposition::Discard
                            })
                    })
                && ability
                    .activation_cost
                    .as_ref()
                    .is_some_and(crate::state::LockedCost::discards_source)
        };
        self.stack_objects()
            .into_iter()
            .chain(self.active_flow().stack.live_resolving())
            .any(|object| {
                let Some(state) = query
                    .resolution_object(object)
                    .or_else(|| query.object(object))
                else {
                    return false;
                };
                announced(state)
            })
            || self.state.last_known.iter().any(|(_, announcement)| {
                announcement.game == snapshot.game
                    && announcement.visibility == crate::state::VisibilityScope::Public
                    && announced(&announcement.object)
            })
    }

    pub(in crate::game) fn printed_hand_snapshot(
        &self,
        id: LastKnownId,
    ) -> Option<&LastKnownState> {
        let query = self.rules_query();
        let snapshot = query.last_known(id)?;
        let card = snapshot.object.representation.card_like()?;
        // This supported profile discloses printed card information. Modified
        // hidden rows need their own explicit disclosure, never a blanket grant.
        if !matches!(snapshot.object.role, ObjectRole::ZoneCard)
            || snapshot.object.location.container.is_some()
            || card.face.face_down.is_some()
            || card.copy.is_some()
            || !snapshot.object.counters.is_empty()
            || !snapshot.object.designations.is_empty()
            || !snapshot.relations.is_empty()
            || !query
                .active_game()
                .regions
                .get(snapshot.object.location.region)
                .is_some_and(|region| {
                    region.kind == ZoneKind::Hand
                        && region.scope == RegionScope::Player(snapshot.effective_owner)
                })
        {
            return None;
        }
        Some(snapshot)
    }
}
