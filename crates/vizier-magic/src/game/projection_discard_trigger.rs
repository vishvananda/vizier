//! The announced trigger of a discarded card, such as madness or "when you
//! discard this card", names that card to every player (rule 603.3). It
//! discloses the discarded source only. The former private hand occurrence
//! never aliases a physical successor.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::MagicEngine;
use crate::state::{
    CardSubstrate, LastKnownId, LastKnownState, ObjectReference, ObjectRole, PendingTriggerOrigin,
    StackAbilityKind, TriggerPlacement, TypedValue, VisibilityScope, ZoneKind,
};
use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityZone, ProgramId, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_core::PlayerId;

impl MagicEngine {
    /// A token names the card whose ability made it. That ability was
    /// announced from the hand (rules 602.2a and 603.3), so the token keeps
    /// the card public after the ability left the stack.
    pub(in crate::game) fn public_hand_token_source_snapshot(&self, id: LastKnownId) -> bool {
        if self.printed_hand_snapshot(id).is_none() {
            return false;
        }
        let query = self.rules_query();
        let creator = ObjectReference::LastKnown(id);
        query
            .objects_in(query.location(ZoneKind::Battlefield, None))
            .iter()
            .filter_map(|&object| query.object(object))
            .filter_map(|object| object.representation.card_like())
            .any(|card| match &card.substrate {
                CardSubstrate::Token { created_by, .. } => *created_by == creator,
                CardSubstrate::Components { .. }
                | CardSubstrate::Opaque { .. }
                | CardSubstrate::Virtual { .. } => false,
            })
    }

    pub(in crate::game) fn public_discard_trigger_snapshot(&self, id: LastKnownId) -> bool {
        let Some(snapshot) = self.printed_hand_snapshot(id) else {
            return false;
        };
        let query = self.rules_query();
        let selects = |state: &crate::state::ObjectState| {
            let ObjectRole::StackAbility(ability) = &state.role else {
                return false;
            };
            matches!(ability.kind, StackAbilityKind::Triggered { .. })
                && ability.owner == snapshot.effective_owner
                && self.discard_trigger_witness(
                    snapshot,
                    &ability.source,
                    ability.controller,
                    ability.definition,
                    ability.program,
                    &ability.captured,
                )
        };
        self.stack_objects()
            .iter()
            .copied()
            .chain(self.active_flow().stack.live_resolving())
            .any(|object| {
                query
                    .resolution_object(object)
                    .or_else(|| query.object(object))
                    .is_some_and(selects)
            })
            || self.state.last_known.iter().any(|(_, announcement)| {
                announcement.game == snapshot.game
                    && announcement.visibility == VisibilityScope::Public
                    && selects(&announcement.object)
            })
            || self.active_flow().pending_triggers.iter().any(|trigger| {
                let PendingTriggerOrigin::Card {
                    source,
                    ability,
                    program,
                } = &trigger.origin
                else {
                    return false;
                };
                trigger.placement == TriggerPlacement::Ready
                    && self.discard_trigger_witness(
                        snapshot,
                        source,
                        trigger.controller,
                        *ability,
                        *program,
                        &trigger.captured,
                    )
            })
    }

    fn discard_trigger_witness(
        &self,
        snapshot: &LastKnownState,
        source: &ObjectReference,
        controller: PlayerId,
        definition: AbilityDefId,
        program: ProgramId,
        captures: &[TypedValue],
    ) -> bool {
        if *source != ObjectReference::LastKnown(snapshot.id)
            || controller != snapshot.effective_owner
            || !snapshot.characteristics.abilities.contains(&definition)
        {
            return false;
        }
        self.printed_discard_trigger(snapshot, definition)
            .is_some_and(|ability| {
                ability.programs.resolution == Some(program)
                    && crate::game::trigger_capture_schema::valid(
                        ability,
                        self.pack.catalog(),
                        captures,
                    )
            })
    }

    /// The printed "when you discard this card" ability of the snapshot.
    fn printed_discard_trigger(
        &self,
        snapshot: &LastKnownState,
        definition: AbilityDefId,
    ) -> Option<&AbilityDefinition> {
        let catalog = self.pack.catalog();
        let card = snapshot.object.representation.card_like()?;
        let ability = catalog.ability(definition)?;
        let trigger = ability.trigger.as_ref()?;
        (catalog
            .face(card.face.face)
            .is_some_and(|face| face.abilities.contains(&definition))
            && ability.active_zones.zones.contains(&AbilityZone::Hand)
            && trigger.event == TriggerEventKind::ZoneChange
            && trigger.from_zone == Some(AbilityZone::Hand)
            && trigger.zone_change_reason == ZoneChangeReasonFilter::Discard
            && trigger.subject == TriggerSubject::Source)
            .then_some(ability)
    }
}

#[cfg(test)]
#[path = "projection_discard_trigger_tests.rs"]
mod tests;
