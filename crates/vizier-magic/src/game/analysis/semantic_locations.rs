//! Scoped location metadata, without membership, private order or forgetting epochs.
use super::SimulationError;
use crate::MagicEngine;
use crate::state::{
    ObjectLocation, RegionConfiguration, RegionContainerConfiguration, RegionContainerId, RegionId,
};
use std::collections::{BTreeMap, BTreeSet};

const MAX_LOCATION_NODES: usize = 1024;

pub use vizier_engine::{SemanticContainerHandle, SemanticLocation, SemanticRegionHandle};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticContainer {
    /// Identity is local to the containing semantic region.
    pub handle: SemanticContainerHandle,
    pub configuration: RegionContainerConfiguration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticRegion {
    pub handle: SemanticRegionHandle,
    /// A unit flow is the graph's selected active flow, not an arbitrary flow.
    pub configuration: RegionConfiguration<()>,
    /// Only referenced containers; this is not a complete topology inventory.
    pub containers: Vec<SemanticContainer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticLocations {
    pub regions: Vec<SemanticRegion>,
}

#[derive(Default)]
pub(super) struct Locations {
    regions: Vec<SemanticRegion>,
    bindings: BTreeMap<RegionId, usize>,
    containers: BTreeMap<(RegionId, RegionContainerId), SemanticContainerHandle>,
}

impl Locations {
    pub(super) fn bind(
        &mut self,
        engine: &MagicEngine,
        location: &ObjectLocation,
    ) -> Result<SemanticLocation, SimulationError> {
        let game = engine.rules_query().active_game();
        let region = game
            .regions
            .get(location.region)
            .ok_or(SimulationError::InvalidObservation)?;
        let configuration = region.configuration().try_map_flow(|flow| {
            if *flow == engine.active_flow_id() {
                Ok(())
            } else {
                Err(SimulationError::IncompleteKnowledge)
            }
        })?;
        crate::state::validate_region_configuration(game, &region.configuration())
            .map_err(|_| SimulationError::InvalidObservation)?;
        if location.container.is_some() && !crate::state::region_allows_containers(region.kind) {
            return Err(SimulationError::InvalidObservation);
        }
        let index = if let Some(index) = self.bindings.get(&location.region) {
            *index
        } else {
            self.charge()?;
            let index = self.regions.len();
            self.regions.push(SemanticRegion {
                handle: SemanticRegionHandle(index as u64 + 1),
                configuration,
                containers: Vec::new(),
            });
            self.bindings.insert(location.region, index);
            index
        };
        let container = location
            .container
            .map(|id| {
                let container = region
                    .containers
                    .get(id)
                    .ok_or(SimulationError::InvalidObservation)?;
                if let Some(handle) = self.containers.get(&(location.region, id)) {
                    return Ok(*handle);
                }
                self.charge()?;
                let handle =
                    SemanticContainerHandle(self.regions[index].containers.len() as u64 + 1);
                self.regions[index].containers.push(SemanticContainer {
                    handle,
                    configuration: container.configuration(),
                });
                self.containers.insert((location.region, id), handle);
                Ok(handle)
            })
            .transpose()?;
        location.try_map_references(
            |_| Ok(self.regions[index].handle),
            |_, _| container.ok_or(SimulationError::InvalidObservation),
        )
    }

    fn charge(&self) -> Result<(), SimulationError> {
        if self.regions.len().saturating_add(self.containers.len()) >= MAX_LOCATION_NODES {
            Err(SimulationError::WorkBudget)
        } else {
            Ok(())
        }
    }

    pub(super) fn finish(self) -> SemanticLocations {
        SemanticLocations {
            regions: self.regions,
        }
    }
}

/// Independent local bindings. They are not a transport or permission to read a
/// live engine's private region inventory.
pub struct SemanticLocationBindings {
    regions: BTreeMap<SemanticRegionHandle, RegionId>,
    containers: BTreeMap<(SemanticRegionHandle, SemanticContainerHandle), RegionContainerId>,
}

impl SemanticLocations {
    /// Match against the topology of an independently initialized engine. Every
    /// region/container must have one exact configuration match; ambiguous equal
    /// configurations need a richer topology binding rather than arbitrary order.
    /// No memberships, epochs or contents are restored by this operation.
    ///
    /// # Errors
    /// Rejects excessive metadata/local topology, missing or ambiguous matches,
    /// duplicate/zero identities and attempts to alias distinct nodes.
    pub fn bind_existing(
        &self,
        engine: &MagicEngine,
    ) -> Result<SemanticLocationBindings, SimulationError> {
        if self.regions.len() > MAX_LOCATION_NODES {
            return Err(SimulationError::WorkBudget);
        }
        let count = self
            .regions
            .iter()
            .fold(self.regions.len(), |count, region| {
                count.saturating_add(region.containers.len())
            });
        let game = engine.rules_query().active_game();
        if count > MAX_LOCATION_NODES || game.regions.len() > MAX_LOCATION_NODES {
            return Err(SimulationError::WorkBudget);
        }
        let mut result = SemanticLocationBindings {
            regions: BTreeMap::new(),
            containers: BTreeMap::new(),
        };
        let mut used = BTreeSet::new();
        for region in &self.regions {
            if region.handle.0 == 0 || result.regions.contains_key(&region.handle) {
                return Err(SimulationError::InvalidObservation);
            }
            let expected = region
                .configuration
                .try_map_flow(|()| Ok::<_, SimulationError>(engine.active_flow_id()))?;
            crate::state::validate_region_configuration(game, &expected)
                .map_err(|_| SimulationError::InvalidObservation)?;
            if !region.containers.is_empty()
                && !crate::state::region_allows_containers(expected.kind)
            {
                return Err(SimulationError::InvalidObservation);
            }
            let mut matches = game
                .regions
                .iter()
                .filter(|(_, value)| value.configuration() == expected);
            let (id, local) = matches.next().ok_or(SimulationError::IncompleteKnowledge)?;
            if matches.next().is_some() || !used.insert(id) {
                return Err(SimulationError::IncompleteKnowledge);
            }
            if local.containers.len() > MAX_LOCATION_NODES {
                return Err(SimulationError::WorkBudget);
            }
            result.regions.insert(region.handle, id);
            let mut used_containers = BTreeSet::new();
            for container in &region.containers {
                let key = (region.handle, container.handle);
                if container.handle.0 == 0 || result.containers.contains_key(&key) {
                    return Err(SimulationError::InvalidObservation);
                }
                let mut matches = local
                    .containers
                    .iter()
                    .filter(|(_, value)| value.configuration() == container.configuration);
                let (id, _) = matches.next().ok_or(SimulationError::IncompleteKnowledge)?;
                if matches.next().is_some() || !used_containers.insert(id) {
                    return Err(SimulationError::IncompleteKnowledge);
                }
                result.containers.insert(key, id);
            }
        }
        Ok(result)
    }
}

impl SemanticLocationBindings {
    /// # Errors
    /// Rejects an unbound region or a container belonging to another region.
    pub fn location(&self, location: &SemanticLocation) -> Result<ObjectLocation, SimulationError> {
        location.try_map_references(
            |region| {
                self.regions
                    .get(region)
                    .copied()
                    .ok_or(SimulationError::IncompleteKnowledge)
            },
            |region, container| {
                self.containers
                    .get(&(*region, *container))
                    .copied()
                    .ok_or(SimulationError::IncompleteKnowledge)
            },
        )
    }
}
