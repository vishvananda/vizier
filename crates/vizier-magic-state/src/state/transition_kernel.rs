//! Magic's state access and rule hooks for the shared zone-change planner.

use std::borrow::Cow;

use vizier_engine::transition::{
    TransitionObject, ZoneChangeFailure, ZoneChangeRules, ZoneChangeState,
};

use super::{
    GameInstanceId, LastKnownId, MagicState, ObjectId, ObjectLocation, RegionOrder,
    RegionPlacement, ZoneChangeContext, ZoneChangeError, ZoneChangeRequest, ZonePosition,
    ZoneSuccessor, ZoneTransition,
};

impl vizier_engine::transition::ZoneChangeRequest for ZoneChangeRequest {
    fn object(&self) -> ObjectId {
        self.object
    }
}

impl vizier_engine::transition::ZoneSuccessor for ZoneSuccessor {
    fn destination(&self) -> TransitionObject {
        TransitionObject {
            object: self.object.id,
            game: self.object.game,
            location: self.object.location,
        }
    }

    fn set_position(&mut self, position: ZonePosition) {
        self.to = position;
    }
}

impl vizier_engine::transition::ZoneTransition for ZoneTransition {
    type Successor = ZoneSuccessor;

    fn source(&self) -> TransitionObject {
        TransitionObject {
            object: self.old_object,
            game: self.last_known.game,
            location: self.from.location,
        }
    }

    fn successors(&self) -> &[ZoneSuccessor] {
        &self.successors
    }

    fn successors_mut(&mut self) -> &mut [ZoneSuccessor] {
        &mut self.successors
    }
}

impl ZoneChangeState for MagicState {
    type Request = ZoneChangeRequest;
    type Transition = ZoneTransition;
    type Error = ZoneChangeError;

    fn object_game(&self, object: ObjectId) -> Option<GameInstanceId> {
        self.objects().get(object).map(|object| object.game)
    }

    fn last_known_count(&self) -> usize {
        self.last_known.len()
    }

    fn membership(
        &self,
        game: GameInstanceId,
        location: ObjectLocation,
    ) -> Result<(RegionOrder, Vec<ObjectId>), ZoneChangeError> {
        super::membership_values(self, game, location)
            .map(|(order, objects)| (order, objects.to_vec()))
    }
}

impl ZoneChangeRules<ZoneChangeContext<'_>> for MagicState {
    fn replace_request<'a>(
        &self,
        request: &'a ZoneChangeRequest,
    ) -> Result<Cow<'a, ZoneChangeRequest>, ZoneChangeError> {
        super::replacement::replace_leaving_battlefield(self, request)
    }

    fn build_transition(
        &self,
        context: &ZoneChangeContext<'_>,
        request: &ZoneChangeRequest,
        last_known: LastKnownId,
    ) -> Result<(ZoneTransition, Vec<RegionPlacement>), ZoneChangeError> {
        super::build_transition(
            self,
            context.catalog,
            context.characteristic_rules,
            request,
            self.next_event,
            self.next_timestamp,
            last_known,
        )
    }

    fn expand_departures(
        &self,
        context: &ZoneChangeContext<'_>,
        pending: &mut [(ZoneTransition, Vec<RegionPlacement>)],
    ) -> Result<(), ZoneChangeError> {
        crate::state::mutated_components::split_departures(self, context.catalog, pending)
    }
}

impl From<ZoneChangeFailure> for ZoneChangeError {
    fn from(error: ZoneChangeFailure) -> Self {
        match error {
            ZoneChangeFailure::EmptyBatch => Self::EmptyBatch,
            ZoneChangeFailure::UnknownObject => Self::UnknownObject,
            ZoneChangeFailure::DuplicateObject => Self::DuplicateObject,
            ZoneChangeFailure::CrossGameBatch => Self::CrossGameBatch,
            ZoneChangeFailure::IdentityExhausted => Self::IdentityExhausted,
            ZoneChangeFailure::UnknownRegion => Self::UnknownRegion,
            ZoneChangeFailure::MissingRegionMembership => Self::MissingRegionMembership,
            ZoneChangeFailure::InvalidPlacement => Self::InvalidPlacement,
            ZoneChangeFailure::TransitionMismatch => Self::TransitionMismatch,
        }
    }
}
