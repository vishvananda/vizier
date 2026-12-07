//! Simultaneous zone-change planning over a game's own state and payloads.
//!
//! Planning reads one pre-transition state. It reserves identities locally and
//! removes all departures before placing successors in request order. The game
//! supplies replacement, snapshot and successor rules; only its committed-event
//! reducer may install the resulting plan. A plan is not an admitted event.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use vizier_core::ObjectId;

use crate::ids::{GameInstanceId, LastKnownId};
use crate::region::{ObjectLocation, RegionOrder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionPlacement {
    Top,
    Bottom,
    Position(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZonePosition {
    pub location: ObjectLocation,
    pub index: u32,
}

/// An object occurrence in a game-scoped region or container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransitionObject {
    pub object: ObjectId,
    pub game: GameInstanceId,
    pub location: ObjectLocation,
}

/// Failures owned by the shared planner, converted into the game's error type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneChangeFailure {
    EmptyBatch,
    UnknownObject,
    DuplicateObject,
    CrossGameBatch,
    IdentityExhausted,
    UnknownRegion,
    MissingRegionMembership,
    InvalidPlacement,
    TransitionMismatch,
}

/// The source identity is validated before any rule hook is called.
pub trait ZoneChangeRequest: Clone {
    fn object(&self) -> ObjectId;
}

pub trait ZoneSuccessor {
    fn destination(&self) -> TransitionObject;
    /// Set the destination position, including its location, without changing
    /// the successor's identity or game payload.
    fn set_position(&mut self, position: ZonePosition);
}

pub trait ZoneTransition {
    type Successor: ZoneSuccessor;

    fn source(&self) -> TransitionObject;
    fn successors(&self) -> &[Self::Successor];
    fn successors_mut(&mut self) -> &mut [Self::Successor];
}

/// Read access only. The game retains ownership of its arenas and payloads.
pub trait ZoneChangeState {
    type Request: ZoneChangeRequest;
    type Transition: ZoneTransition;
    type Error: From<ZoneChangeFailure> + Clone;

    /// Must reject stale generations as well as unknown slots.
    fn object_game(&self, object: ObjectId) -> Option<GameInstanceId>;
    /// The append-only snapshot arena's next index, without allocating it.
    fn last_known_count(&self) -> usize;
    /// Return a planning copy; container identities are local to their region,
    /// and region identities are local to their game.
    ///
    /// # Errors
    /// Returns the game's unknown-region or unknown-container error.
    fn membership(
        &self,
        game: GameInstanceId,
        location: ObjectLocation,
    ) -> Result<(RegionOrder, Vec<ObjectId>), Self::Error>;
}

/// Rules interleaved with the shared planner. Hooks must read the same original
/// state, retain the request's source identity and leave authoritative state
/// unchanged. The context supplies pinned definitions and characteristic rules.
pub trait ZoneChangeRules<C>: ZoneChangeState {
    /// # Errors
    /// Propagates a failed game-specific replacement.
    fn replace_request<'a>(
        &self,
        request: &'a Self::Request,
    ) -> Result<Cow<'a, Self::Request>, Self::Error>;

    /// Capture the original object and construct zero or more successors, with
    /// one placement per successor, using the supplied snapshot identity.
    ///
    /// # Errors
    /// Propagates snapshot, characteristic or successor-construction failures.
    fn build_transition(
        &self,
        context: &C,
        request: &Self::Request,
        last_known: LastKnownId,
    ) -> Result<(Self::Transition, Vec<RegionPlacement>), Self::Error>;

    /// Expand departures that need several successors, before any positions
    /// are resolved. Preserve source order and each transition's snapshot.
    ///
    /// # Errors
    /// Propagates expansion or allocation failures.
    fn expand_departures(
        &self,
        context: &C,
        pending: &mut [(Self::Transition, Vec<RegionPlacement>)],
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneChangePlan<T> {
    pub game: GameInstanceId,
    pub transitions: Vec<T>,
}

/// Build simultaneous transitions without mutating or allocating in the state.
/// The game appends its relation and record changes before reducer admission.
///
/// # Errors
/// Rejects empty, stale, duplicate or cross-game source batches, exhausted
/// snapshot identities, invalid memberships/placements, and game-hook failures.
pub fn propose_zone_changes<S, C>(
    state: &S,
    context: &C,
    requests: &[S::Request],
) -> Result<ZoneChangePlan<S::Transition>, S::Error>
where
    S: ZoneChangeRules<C>,
{
    let first = requests.first().ok_or(ZoneChangeFailure::EmptyBatch)?;
    let game = state
        .object_game(first.object())
        .ok_or(ZoneChangeFailure::UnknownObject)?;
    let mut seen = BTreeSet::new();
    for request in requests {
        if !seen.insert(request.object()) {
            return Err(ZoneChangeFailure::DuplicateObject.into());
        }
        let source_game = state
            .object_game(request.object())
            .ok_or(ZoneChangeFailure::UnknownObject)?;
        if source_game != game {
            return Err(ZoneChangeFailure::CrossGameBatch.into());
        }
    }
    let mut pending = Vec::with_capacity(requests.len());
    for (offset, request) in requests.iter().enumerate() {
        let request = state.replace_request(request)?;
        let last_known = state
            .last_known_count()
            .checked_add(offset)
            .and_then(|index| u32::try_from(index).ok())
            .map(LastKnownId::from_index)
            .ok_or(ZoneChangeFailure::IdentityExhausted)?;
        pending.push(state.build_transition(context, &request, last_known)?);
    }
    state.expand_departures(context, &mut pending)?;
    Ok(ZoneChangePlan {
        game,
        transitions: resolve_positions(state, pending)?,
    })
}

fn resolve_positions<S: ZoneChangeState>(
    state: &S,
    mut pending: Vec<(S::Transition, Vec<RegionPlacement>)>,
) -> Result<Vec<S::Transition>, S::Error> {
    let mut memberships = BTreeMap::new();
    for (transition, _) in &pending {
        let locations = std::iter::once(transition.source()).chain(
            transition
                .successors()
                .iter()
                .map(ZoneSuccessor::destination),
        );
        for object in locations {
            if let std::collections::btree_map::Entry::Vacant(entry) =
                memberships.entry((object.game, object.location))
            {
                entry.insert(state.membership(object.game, object.location)?);
            }
        }
    }
    for (transition, _) in &pending {
        let source = transition.source();
        let (_, objects) = memberships
            .get_mut(&(source.game, source.location))
            .ok_or(ZoneChangeFailure::UnknownRegion)?;
        let index = objects
            .iter()
            .position(|object| *object == source.object)
            .ok_or(ZoneChangeFailure::MissingRegionMembership)?;
        objects.remove(index);
    }
    for (transition, placements) in &mut pending {
        if transition.successors().len() != placements.len() {
            return Err(ZoneChangeFailure::TransitionMismatch.into());
        }
        for (successor, placement) in transition.successors_mut().iter_mut().zip(placements) {
            let destination = successor.destination();
            let (order, objects) = memberships
                .get_mut(&(destination.game, destination.location))
                .ok_or(ZoneChangeFailure::UnknownRegion)?;
            let index = placement_index(*order, *placement, objects.len())?;
            successor.set_position(ZonePosition {
                location: destination.location,
                index: u32::try_from(index).map_err(|_| ZoneChangeFailure::InvalidPlacement)?,
            });
            objects.insert(index, destination.object);
        }
    }
    Ok(pending
        .into_iter()
        .map(|(transition, _)| transition)
        .collect())
}

/// Compute an insertion index using the region's declared order.
///
/// # Errors
/// Rejects a position past the end or outside the platform's index domain.
pub fn placement_index(
    order: RegionOrder,
    placement: RegionPlacement,
    length: usize,
) -> Result<usize, ZoneChangeFailure> {
    match placement {
        RegionPlacement::Top => match order {
            RegionOrder::TopAtStart | RegionOrder::Cyclic => Ok(0),
            RegionOrder::TopAtEnd | RegionOrder::Unordered => Ok(length),
        },
        RegionPlacement::Bottom => match order {
            RegionOrder::TopAtEnd => Ok(0),
            RegionOrder::TopAtStart | RegionOrder::Cyclic | RegionOrder::Unordered => Ok(length),
        },
        RegionPlacement::Position(position) => {
            let index =
                usize::try_from(position).map_err(|_| ZoneChangeFailure::InvalidPlacement)?;
            (index <= length)
                .then_some(index)
                .ok_or(ZoneChangeFailure::InvalidPlacement)
        }
    }
}

/// Preserve the slot while creating the next object incarnation.
///
/// # Errors
/// Refuses generation exhaustion instead of wrapping into a stale identity.
pub fn successor_id(object: ObjectId) -> Result<ObjectId, ZoneChangeFailure> {
    object
        .generation
        .checked_add(1)
        .map(|generation| ObjectId::from_parts(object.slot, generation))
        .ok_or(ZoneChangeFailure::IdentityExhausted)
}
