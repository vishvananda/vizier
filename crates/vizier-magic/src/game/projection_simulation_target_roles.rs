//! Canonical current-card roles reached through permitted selected targets.
//! In the admitted one-target profile each public target chain has at most one
//! current endpoint. Its original stack occurrence distinguishes that endpoint
//! without exporting allocation IDs or inventing continuity with a graveyard card.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{ObjectId, PlayerId};

use crate::game::in_flight::InFlightStage;
use crate::state::{ObjectReference, ObjectRole, StackChoices, TargetRef};
use crate::{MagicEngine, MagicView, SimulationError, ViewerProjection};

impl MagicEngine {
    pub(super) fn simulation_target_roles(
        &self,
        viewer: PlayerId,
        view: &MagicView,
        projection: &ViewerProjection,
        roles: &mut BTreeMap<ObjectId, Vec<(usize, u8)>>,
    ) -> Result<(), SimulationError> {
        if view.stack.len() > crate::MAX_SIMULATION_STACK_ENTRIES {
            return Err(SimulationError::InvalidObservation);
        }
        for (index, entry) in view.stack.iter().enumerate() {
            if entry.face_down {
                return Err(SimulationError::IncompleteKnowledge);
            }
            let object = projection
                .resolve(entry.handle)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            let choices = match &self
                .rules_query()
                .object(object)
                .ok_or(SimulationError::IncompleteKnowledge)?
                .role
            {
                ObjectRole::Spell(spell) => &spell.choices,
                ObjectRole::StackAbility(ability) => &ability.choices,
                ObjectRole::ZoneCard
                | ObjectRole::Permanent(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => return Err(SimulationError::UnsupportedProfile),
            };
            if let Some(TargetRef::Object(target)) = single_target(choices)?
                && self.rules_query().object(target).is_none()
                && let Some(current) = self.simulation_past_target_endpoint(viewer, target)?
            {
                // Same role as a directly selected target of this stack entry.
                // The public past-spell DTO retains the intervening chain.
                roles.entry(current).or_default().push((index, 1));
            }
        }
        if let Some(payment) = &view.payment {
            if payment.authority != viewer || payment.subject != viewer {
                return Err(SimulationError::UnsupportedTiming);
            }
            let pending = self
                .in_flight
                .as_ref()
                .ok_or(SimulationError::IncompleteKnowledge)?;
            let InFlightStage::Payment(choices) = &pending.stage else {
                return Err(SimulationError::UnsupportedTiming);
            };
            if let Some(TargetRef::Object(target)) = single_target(choices)? {
                // No other transaction can remove a target during the admitted
                // ordinary basic-mana payment. This relation is recipient-only.
                if self.rules_query().object(target).is_none() {
                    return Err(SimulationError::IncompleteKnowledge);
                }
                roles.entry(target).or_default().push((view.stack.len(), 3));
            }
        }
        for occurrences in roles.values_mut() {
            occurrences.sort_unstable();
            occurrences.dedup();
        }
        Ok(())
    }

    fn simulation_past_target_endpoint(
        &self,
        viewer: PlayerId,
        mut object: ObjectId,
    ) -> Result<Option<ObjectId>, SimulationError> {
        let mut seen = BTreeSet::new();
        loop {
            if self.rules_query().object(object).is_some() {
                return Ok(Some(object));
            }
            if seen.len() >= crate::MAX_SIMULATION_PAST_OBJECTS || !seen.insert(object) {
                return Err(SimulationError::InvalidObservation);
            }
            let id = self
                .state
                .last_known
                .latest_for(object)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            let mut projection = ViewerProjection::new(viewer, 1);
            // The production owner must establish public/recipient visibility
            // and face-up identity before a past role or choice is inspected.
            let source = self
                .stack_ability_source(viewer, &ObjectReference::LastKnown(id), &mut projection)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            let ObjectRole::Spell(spell) = &source.state.role else {
                return if matches!(source.state.role, ObjectRole::Permanent(_)) {
                    Ok(None)
                } else {
                    Err(SimulationError::UnsupportedProfile)
                };
            };
            match single_target(&spell.choices)? {
                Some(TargetRef::Object(target)) => object = target,
                Some(TargetRef::Player(_)) | None => return Ok(None),
                Some(TargetRef::Team(_)) => return Err(SimulationError::UnsupportedProfile),
            }
        }
    }
}

fn single_target(choices: &StackChoices) -> Result<Option<TargetRef>, SimulationError> {
    let mut targets = choices.targets();
    let selected = targets.next().cloned();
    if targets.next().is_some() {
        return Err(SimulationError::UnsupportedProfile);
    }
    Ok(selected)
}
