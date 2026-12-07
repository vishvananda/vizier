//! Minimal state and rule hooks for driving the production zone-change planner.
//! No reducer, protocol or card model is duplicated here.

use std::borrow::Cow;
use std::collections::BTreeMap;

use vizier_core::ObjectId;
use vizier_engine::ids::{GameInstanceId, LastKnownId};
use vizier_engine::region::{ObjectLocation, RegionOrder};
use vizier_engine::transition::{
    RegionPlacement, TransitionObject, ZoneChangeFailure, ZoneChangeRules, ZoneChangeState,
    ZonePosition, successor_id,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceRequest {
    pub object: ObjectId,
    pub destination: Option<(GameInstanceId, ObjectLocation, RegionPlacement)>,
}

impl vizier_engine::transition::ZoneChangeRequest for ReferenceRequest {
    fn object(&self) -> ObjectId {
        self.object
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceSuccessor {
    pub object: TransitionObject,
    pub position: ZonePosition,
}

impl vizier_engine::transition::ZoneSuccessor for ReferenceSuccessor {
    fn destination(&self) -> TransitionObject {
        self.object
    }

    fn set_position(&mut self, position: ZonePosition) {
        self.position = position;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceTransition {
    pub before: TransitionObject,
    pub last_known: LastKnownId,
    pub successors: Vec<ReferenceSuccessor>,
}

impl vizier_engine::transition::ZoneTransition for ReferenceTransition {
    type Successor = ReferenceSuccessor;

    fn source(&self) -> TransitionObject {
        self.before
    }

    fn successors(&self) -> &[ReferenceSuccessor] {
        &self.successors
    }

    fn successors_mut(&mut self) -> &mut [ReferenceSuccessor] {
        &mut self.successors
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceZoneState {
    pub objects: BTreeMap<ObjectId, TransitionObject>,
    pub regions: BTreeMap<(GameInstanceId, ObjectLocation), (RegionOrder, Vec<ObjectId>)>,
    pub last_known_count: usize,
}

impl ZoneChangeState for ReferenceZoneState {
    type Request = ReferenceRequest;
    type Transition = ReferenceTransition;
    type Error = ZoneChangeFailure;

    fn object_game(&self, object: ObjectId) -> Option<GameInstanceId> {
        self.objects.get(&object).map(|object| object.game)
    }

    fn last_known_count(&self) -> usize {
        self.last_known_count
    }

    fn membership(
        &self,
        game: GameInstanceId,
        location: ObjectLocation,
    ) -> Result<(RegionOrder, Vec<ObjectId>), ZoneChangeFailure> {
        self.regions
            .get(&(game, location))
            .cloned()
            .ok_or(ZoneChangeFailure::UnknownRegion)
    }
}

/// Reference rules move or retire one object and retain its pre-change snapshot.
impl ZoneChangeRules<()> for ReferenceZoneState {
    fn replace_request<'a>(
        &self,
        request: &'a ReferenceRequest,
    ) -> Result<Cow<'a, ReferenceRequest>, ZoneChangeFailure> {
        Ok(Cow::Borrowed(request))
    }

    fn build_transition(
        &self,
        (): &(),
        request: &ReferenceRequest,
        last_known: LastKnownId,
    ) -> Result<(ReferenceTransition, Vec<RegionPlacement>), ZoneChangeFailure> {
        let before = *self
            .objects
            .get(&request.object)
            .ok_or(ZoneChangeFailure::UnknownObject)?;
        let mut successors = Vec::new();
        let mut placements = Vec::new();
        if let Some((game, location, placement)) = request.destination {
            successors.push(ReferenceSuccessor {
                object: TransitionObject {
                    object: successor_id(request.object)?,
                    game,
                    location,
                },
                position: ZonePosition { location, index: 0 },
            });
            placements.push(placement);
        }
        Ok((
            ReferenceTransition {
                before,
                last_known,
                successors,
            },
            placements,
        ))
    }

    fn expand_departures(
        &self,
        (): &(),
        _: &mut [(ReferenceTransition, Vec<RegionPlacement>)],
    ) -> Result<(), ZoneChangeFailure> {
        Ok(())
    }
}

#[cfg(test)]
#[path = "reference_transition_tests.rs"]
mod tests;
