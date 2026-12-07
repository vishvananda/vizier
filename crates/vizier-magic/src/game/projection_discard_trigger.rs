//! A printed Madness announcement discloses its discarded source capture only.
//! Its former private hand occurrence never aliases a physical successor.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::MagicEngine;
use crate::state::{
    LastKnownId, LastKnownState, ObjectReference, ObjectRole, PendingTriggerOrigin,
    StackAbilityKind, TriggerPlacement, TypedValue, VisibilityScope,
};
use vizier_content_magic::{
    AbilityDefId, AbilityZone, ProgramId, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_core::PlayerId;
use vizier_rules::{ActionKind, Operation};

impl MagicEngine {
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
            .into_iter()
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
            || !matches!(
                captures,
                [TypedValue::Object(
                    ObjectReference::Live(_) | ObjectReference::LastKnown(_),
                )]
            )
        {
            return false;
        }
        let catalog = self.pack.catalog();
        let Some(card) = snapshot.object.representation.card_like() else {
            return false;
        };
        let Some(ability) = catalog.ability(definition) else {
            return false;
        };
        let Some(trigger) = &ability.trigger else {
            return false;
        };
        ability.programs.resolution == Some(program)
            && crate::game::trigger_capture_schema::valid(ability, catalog, captures)
            && catalog.face(card.face.face).is_some_and(|face| face.madness_cost.is_some() && face.abilities.contains(&definition))
            && ability.active_zones.zones == [AbilityZone::Hand]
            && trigger.event == TriggerEventKind::ZoneChange
            && trigger.from_zone == Some(AbilityZone::Hand)
            && trigger.to_zone == Some(AbilityZone::Exile)
            && trigger.zone_change_reason == ZoneChangeReasonFilter::Discard
            && trigger.subject == TriggerSubject::Source
            && ability.programs.resolution.and_then(|program| catalog.program(program)).is_some_and(|program| {
                matches!(program.operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::MadnessChoice, inputs, continuation_slot: Some(0), item_bound: 1 }, Operation::Return] if inputs.is_empty())
            })
    }
}

#[cfg(test)]
#[path = "projection_discard_trigger_tests.rs"]
mod tests;
