//! Regions: the ordered containers a game module assigns zone semantics to.
//!
//! A region's kind `Z` and a container's kind `K` are the game's vocabulary.
//! Object membership, order and identity epochs belong here; the static rules
//! a configuration carries are shared by topology construction and rebinding.

use vizier_core::{GenerationalArena, ObjectId, PlayerId, SharedObjectList};

use crate::ids::{FlowId, RegionContainerId, RegionContainerKey, RegionId, TeamId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionScope<F = FlowId> {
    Shared,
    Player(PlayerId),
    Team(TeamId),
    Flow(F),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionOrder {
    Unordered,
    TopAtEnd,
    TopAtStart,
    Cyclic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityPolicy {
    Public,
    OwnerOnly,
    Hidden,
    TopPublic,
}

impl VisibilityPolicy {
    /// Whether this location can obscure object continuity and therefore needs
    /// an identity epoch in recipient projections. An unchanged engine object ID
    /// alone cannot establish recipient continuity across such an epoch.
    #[must_use]
    pub const fn requires_identity_epoch(self) -> bool {
        !matches!(self, Self::Public)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RegionContainerRef {
    pub region: RegionId,
    pub container: RegionContainerId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectLocation<R = RegionId, C = RegionContainerId> {
    pub region: R,
    pub container: Option<C>,
}

/// A recipient-local region identity: a handle a projection issues, never an
/// authoritative region identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SemanticRegionHandle(pub u64);

/// A recipient-local container identity, scoped by its semantic region.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SemanticContainerHandle(pub u64);

/// A location named through recipient-local handles.
pub type SemanticLocation = ObjectLocation<SemanticRegionHandle, SemanticContainerHandle>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionContainerState<K> {
    pub id: RegionContainerId,
    pub kind: K,
    pub order: RegionOrder,
    pub visibility: VisibilityPolicy,
    pub objects: Vec<ObjectId>,
    pub identity_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionState<Z, K> {
    pub id: RegionId,
    pub kind: Z,
    pub scope: RegionScope,
    pub order: RegionOrder,
    pub visibility: VisibilityPolicy,
    pub loose_objects: SharedObjectList,
    pub containers: GenerationalArena<RegionContainerKey, RegionContainerState<K>>,
    pub identity_epoch: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionConfiguration<Z, F = FlowId> {
    pub kind: Z,
    pub scope: RegionScope<F>,
    pub order: RegionOrder,
    pub visibility: VisibilityPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionContainerConfiguration<K> {
    pub kind: K,
    pub order: RegionOrder,
    pub visibility: VisibilityPolicy,
}

impl<Z: Copy, K> RegionState<Z, K> {
    #[must_use]
    pub const fn configuration(&self) -> RegionConfiguration<Z> {
        RegionConfiguration {
            kind: self.kind,
            scope: self.scope,
            order: self.order,
            visibility: self.visibility,
        }
    }
}

impl<K: Copy> RegionContainerState<K> {
    #[must_use]
    pub const fn configuration(&self) -> RegionContainerConfiguration<K> {
        RegionContainerConfiguration {
            kind: self.kind,
            order: self.order,
            visibility: self.visibility,
        }
    }
}

impl<Z: Copy> RegionConfiguration<Z> {
    /// Fresh storage only: this does not restore object membership or knowledge.
    #[must_use]
    pub fn empty_region<K>(&self, id: RegionId) -> RegionState<Z, K> {
        RegionState {
            id,
            kind: self.kind,
            scope: self.scope,
            order: self.order,
            visibility: self.visibility,
            loose_objects: SharedObjectList::new(),
            containers: GenerationalArena::new(),
            identity_epoch: 0,
        }
    }
}

impl<K: Copy> RegionContainerConfiguration<K> {
    #[must_use]
    pub fn empty_container(&self, id: RegionContainerId) -> RegionContainerState<K> {
        RegionContainerState {
            id,
            kind: self.kind,
            order: self.order,
            visibility: self.visibility,
            objects: Vec::new(),
            identity_epoch: 0,
        }
    }
}

impl<Z: Copy, F> RegionConfiguration<Z, F> {
    /// Retain static rules while rebinding the selected flow's identity.
    ///
    /// # Errors
    /// Propagates a missing flow binding. Other scope variants do not call it.
    pub fn try_map_flow<T, E>(
        &self,
        mut flow: impl FnMut(&F) -> Result<T, E>,
    ) -> Result<RegionConfiguration<Z, T>, E> {
        Ok(RegionConfiguration {
            kind: self.kind,
            order: self.order,
            visibility: self.visibility,
            scope: match &self.scope {
                RegionScope::Shared => RegionScope::Shared,
                RegionScope::Player(player) => RegionScope::Player(*player),
                RegionScope::Team(team) => RegionScope::Team(*team),
                RegionScope::Flow(id) => RegionScope::Flow(flow(id)?),
            },
        })
    }
}

impl<R, C> ObjectLocation<R, C> {
    /// Container bindings are scoped by their original region, never globally.
    ///
    /// # Errors
    /// Propagates a rejected region/container binding without mutating this value.
    pub fn try_map_references<T, D, E>(
        &self,
        mut region: impl FnMut(&R) -> Result<T, E>,
        mut container: impl FnMut(&R, &C) -> Result<D, E>,
    ) -> Result<ObjectLocation<T, D>, E> {
        Ok(ObjectLocation {
            region: region(&self.region)?,
            container: self
                .container
                .as_ref()
                .map(|id| container(&self.region, id))
                .transpose()?,
        })
    }
}

#[cfg(test)]
#[path = "region_tests.rs"]
mod tests;
