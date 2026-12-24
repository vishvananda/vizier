//! Only an announced known top may leave a sparse library as its cast commits.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{MagicEngine, SimulationError};
use crate::state::{CardComponentId, ObjectReference, ZoneKind};
use std::sync::Arc;
use vizier_content_magic::CardDefId;
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) struct AnnouncedLibraryCast {
    pub owner: PlayerId,
    pub object: ObjectId,
    definition: CardDefId,
    components: Vec<CardComponentId>,
}

pub(in crate::game) fn announced(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Option<AnnouncedLibraryCast> {
    use crate::game::in_flight::InFlightSubject;
    let cursor = engine.in_flight.as_ref()?;
    if engine.decision_authority(cursor.decision_player) != Some(viewer) {
        return None;
    }
    let (object, back) = match cursor.subject {
        InFlightSubject::Cast(object) => (object, false),
        InFlightSubject::CastBack(object) => (object, true),
        InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return None,
    };
    let owner = cursor.meta.player;
    if !crate::game::library_top_permission::can_cast(engine, owner, object, back) {
        return None;
    }
    let definition = engine.recipient_definition(viewer, object)?;
    let card = engine
        .state
        .objects()
        .get(object)?
        .representation
        .card_like()?;
    let components = card.components().to_vec();
    (!components.is_empty()).then_some(AnnouncedLibraryCast {
        owner,
        object,
        definition,
        components,
    })
}

impl AnnouncedLibraryCast {
    pub(in crate::game) fn completed(&self, engine: &MagicEngine) -> bool {
        engine
            .stack_objects()
            .iter()
            .copied()
            .filter(|object| {
                engine
                    .state
                    .objects()
                    .get(*object)
                    .and_then(|state| state.representation.card_like())
                    .is_some_and(|card| {
                        card.card_definition() == Some(self.definition)
                            && card.components() == self.components
                    })
            })
            .count()
            == 1
    }

    pub(in crate::game) fn permits_library(
        &self,
        before: &[ObjectId],
        after: &[ObjectId],
        engine: &MagicEngine,
    ) -> bool {
        before.last() == Some(&self.object)
            && before.get(..before.len().saturating_sub(1)) == Some(after)
            && self.completed(engine)
    }
}

impl MagicEngine {
    pub(in crate::game) fn accept_cost_library_cast(
        &mut self,
        before: &Self,
    ) -> Result<(), SimulationError> {
        let Some(mut domain) = self.cost_query_regions.as_deref().cloned() else {
            return Ok(());
        };
        let Some(cursor) = &before.in_flight else {
            return Ok(());
        };
        let Some(viewer) = before.decision_authority(cursor.decision_player) else {
            return Ok(());
        };
        let Some(cast) = announced(before, viewer) else {
            return Ok(());
        };
        let location = before.location(ZoneKind::Library, Some(cast.owner));
        let Some(region) = domain.regions.get_mut(&location) else {
            return Ok(());
        };
        let Some(original) = &region.library else {
            return Err(SimulationError::InvalidObservation);
        };
        let after = self.objects_in(self.location(ZoneKind::Library, Some(cast.owner)));
        if after == original {
            return Ok(());
        }
        if !cast.permits_library(original, after, self)
            || region.positions.get(&0) != Some(&ObjectReference::Live(cast.object))
        {
            return Err(SimulationError::IncompleteKnowledge);
        }
        let mut positions = std::collections::BTreeMap::new();
        for (depth, reference) in &region.positions {
            if let Some(depth) = depth.checked_sub(1) {
                positions.insert(depth, reference.clone());
            }
        }
        region.positions = positions;
        region.library = Some(after.to_vec());
        self.cost_query_regions = Some(Arc::new(domain));
        crate::state::forget_derived(&self.state);
        Ok(())
    }
}
