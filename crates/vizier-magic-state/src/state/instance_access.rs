use vizier_core::{ObjectId, PlayerId};

use super::{
    EffectId, EffectState, FlowAddress, GameFlowState, GameInstanceId, GameInstanceState,
    MagicState, ObjectLocation, ObjectState, RegionScope, RelationId, RelationState, ZoneKind,
};

/// Borrowed rules-state access for one explicit game and flow.
///
/// Instance-local region and flow IDs are interpreted within this context.
/// This view grants no command or viewer authority and may read a suspended
/// parent. Callers must validate execution and visibility separately.
#[derive(Debug, Clone, Copy)]
pub struct FlowContext<'state> {
    state: &'state MagicState,
    runtime: &'state super::game_instances::GameRuntime,
    flow: &'state GameFlowState,
    address: FlowAddress,
}

impl MagicState {
    #[must_use]
    #[inline]
    pub const fn active_flow_address(&self) -> FlowAddress {
        self.scheduler.active
    }

    #[must_use]
    #[inline]
    pub const fn active_game_id(&self) -> GameInstanceId {
        self.scheduler.active.game
    }

    #[must_use]
    #[inline]
    pub fn active_object(&self, object: ObjectId) -> Option<&ObjectState> {
        self.instances
            .runtime(self.active_game_id())?
            .objects
            .get(&self.object_directory, object)
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn active_objects(&self) -> impl Iterator<Item = (ObjectId, &ObjectState)> {
        self.objects_in_game(self.active_game_id())
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn objects_in_game(
        &self,
        game: GameInstanceId,
    ) -> impl Iterator<Item = (ObjectId, &ObjectState)> {
        self.objects().in_game(game)
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn active_effects(&self) -> impl Iterator<Item = (EffectId, &EffectState)> {
        self.effects().in_game(self.active_game_id())
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn active_relations(&self) -> impl Iterator<Item = (RelationId, &RelationState)> {
        self.relations().in_game(self.active_game_id())
    }

    /// Returns the selected game from a validated state, without changing root identity.
    ///
    /// # Panics
    ///
    /// Panics if an unchecked serialization record omitted the selected instance.
    #[must_use]
    #[inline]
    pub fn active_instance(&self) -> &GameInstanceState {
        self.instances
            .get(self.active_game_id())
            .expect("validated state has an active game instance")
    }

    /// Borrows the selected rules context, including while it waits for input.
    ///
    /// # Errors
    ///
    /// Rejects an invalid instance or flow in an unchecked serialization record.
    #[inline]
    pub fn active_flow_context(&self) -> Result<FlowContext<'_>, FlowAccessError> {
        self.flow_context(self.scheduler.active)
    }

    /// Direct location lookup in the active game/flow without fetching the flow
    /// entry for shared or player-owned zones.
    #[inline]
    pub fn active_location(
        &self,
        kind: ZoneKind,
        player: Option<PlayerId>,
    ) -> Option<ObjectLocation> {
        let address = self.scheduler.active;
        let runtime = self.instances.runtime(address.game)?;
        if kind == ZoneKind::Stack && player.is_none() {
            let flow = runtime.state.flows.get(address.flow)?;
            return FlowContext {
                state: self,
                runtime,
                flow,
                address,
            }
            .location(kind, None);
        }
        location_in_runtime(runtime, address.flow, kind, player)
    }

    /// Direct region membership read in the active game/flow without fetching
    /// the flow entry.
    #[inline]
    pub fn active_objects_in(&self, location: ObjectLocation) -> Option<&[ObjectId]> {
        let address = self.scheduler.active;
        let runtime = self.instances.runtime(address.game)?;
        objects_in_runtime(runtime, address.flow, location)
    }

    /// Selects an observation's game within the current execution ancestry.
    /// Unrelated games cannot receive observations from this command.
    #[inline]
    pub fn active_or_enclosing_flow(&self, game: GameInstanceId) -> Option<FlowContext<'_>> {
        let mut address = self.active_flow_address();
        for _ in 0..self.instances.len() {
            let context = self.flow_context(address).ok()?;
            if address.game == game {
                return Some(context);
            }
            let parent = context.instance().parent.as_ref()?;
            address = FlowAddress {
                game: parent.game,
                flow: parent.flow,
            };
        }
        None
    }

    /// Borrows an explicit flow without guessing from scheduler order.
    ///
    /// # Errors
    ///
    /// Rejects an unknown game or a missing/stale flow in that game.
    #[inline]
    pub fn flow_context(&self, address: FlowAddress) -> Result<FlowContext<'_>, FlowAccessError> {
        let runtime = self
            .instances
            .runtime(address.game)
            .ok_or(FlowAccessError::MissingGame(address.game))?;
        let instance = &runtime.state;
        let flow = instance
            .flows
            .get(address.flow)
            .ok_or(FlowAccessError::MissingFlow(address))?;
        Ok(FlowContext {
            state: self,
            runtime,
            flow,
            address,
        })
    }
}

impl<'state> FlowContext<'state> {
    /// Visits only this game's owned objects, in canonical ID order.
    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn objects(&self) -> impl Iterator<Item = (ObjectId, &'state ObjectState)> + use<'state> {
        self.runtime.objects.iter()
    }

    /// Visits live records in this game; tombstones require historical access.
    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn records(&self) -> impl Iterator<Item = &'state super::ExtensionRecord> + use<'state> {
        self.state.records().in_game(self.address.game)
    }

    #[must_use]
    #[inline]
    pub fn record(&self, id: super::RecordId) -> Option<&'state super::ExtensionRecord> {
        self.state.records().live_in_game(self.address.game, id)
    }

    /// Visits only this game's owned effects, in canonical ID order.
    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn effects(&self) -> impl Iterator<Item = (EffectId, &'state EffectState)> + use<'state> {
        self.runtime.effects.iter()
    }

    #[must_use]
    #[inline]
    pub fn effects_is_empty(&self) -> bool {
        self.runtime.effects.is_empty()
    }

    #[must_use]
    #[inline]
    pub fn effect(&self, id: EffectId) -> Option<&'state EffectState> {
        self.runtime.effects.get(&self.state.effect_directory, id)
    }

    /// Visits only this game's owned relation payloads, in canonical ID order.
    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn relations(&self) -> impl Iterator<Item = (RelationId, &'state RelationState)> + 'state {
        self.runtime.relations.iter()
    }

    #[must_use]
    #[inline]
    pub fn relations_is_empty(&self) -> bool {
        self.runtime.relations.is_empty()
    }

    #[must_use]
    #[inline]
    pub fn relation(&self, id: RelationId) -> Option<&'state RelationState> {
        self.runtime
            .relations
            .get(&self.state.relation_directory, id)
    }

    #[must_use]
    #[inline]
    pub const fn address(&self) -> FlowAddress {
        self.address
    }

    #[must_use]
    #[inline]
    pub const fn instance(&self) -> &'state GameInstanceState {
        &self.runtime.state
    }

    #[must_use]
    #[inline]
    pub const fn flow(&self) -> &'state GameFlowState {
        self.flow
    }

    /// Finds a player or shared region, or this flow's stack.
    #[inline]
    #[must_use]
    pub fn location(&self, kind: ZoneKind, player: Option<PlayerId>) -> Option<ObjectLocation> {
        if kind == ZoneKind::Stack && player.is_none() {
            let id = self.flow.stack.region;
            if self.runtime.state.regions.get(id).is_some_and(|region| {
                region.kind == ZoneKind::Stack
                    && region.scope == RegionScope::Flow(self.address.flow)
            }) {
                return Some(ObjectLocation {
                    region: id,
                    container: None,
                });
            }
            return scan_region(self.runtime, self.address.flow, kind, None).map(|region| {
                ObjectLocation {
                    region,
                    container: None,
                }
            });
        }
        location_in_runtime(self.runtime, self.address.flow, kind, player)
    }

    /// Reads stored membership, including phased-out permanents, in this game.
    #[inline]
    #[must_use]
    pub fn objects_in(&self, location: ObjectLocation) -> Option<&'state [ObjectId]> {
        objects_in_runtime(self.runtime, self.address.flow, location)
    }

    /// Reads only this game's owned objects; foreign and stale IDs are rejected.
    #[must_use]
    #[inline]
    pub fn object(&self, object: ObjectId) -> Option<&'state ObjectState> {
        self.runtime
            .objects
            .get(&self.state.object_directory, object)
    }
}

#[inline]
fn location_in_runtime(
    runtime: &super::game_instances::GameRuntime,
    flow: super::FlowId,
    kind: ZoneKind,
    player: Option<PlayerId>,
) -> Option<ObjectLocation> {
    let region = match (kind, player) {
        (ZoneKind::Battlefield | ZoneKind::Exile | ZoneKind::Command | ZoneKind::Ante, None) => {
            let slot = match kind {
                ZoneKind::Battlefield => 0,
                ZoneKind::Exile => 1,
                ZoneKind::Command => 2,
                ZoneKind::Ante => 3,
                _ => unreachable!("matched shared zone kind"),
            };
            if let Some(id) = runtime.indexes.shared_regions.get(slot)
                && runtime.state.regions.get(id).is_some_and(|region| {
                    region.kind == kind && region.scope == RegionScope::Shared
                })
            {
                id
            } else {
                resolve_shared_region(runtime, flow, kind, slot)?
            }
        }
        (ZoneKind::Library | ZoneKind::Hand | ZoneKind::Graveyard, Some(player)) => {
            if let Some(regions) = runtime.indexes.player_regions.get(player) {
                let id = match kind {
                    ZoneKind::Library => regions.library,
                    ZoneKind::Hand => regions.hand,
                    ZoneKind::Graveyard => regions.graveyard,
                    _ => unreachable!("matched player-owned zone kind"),
                };
                if runtime.state.regions.get(id).is_some_and(|region| {
                    region.kind == kind && region.scope == RegionScope::Player(player)
                }) {
                    return Some(ObjectLocation {
                        region: id,
                        container: None,
                    });
                }
            }
            resolve_player_region(runtime, flow, kind, player)?
        }
        _ => scan_region(runtime, flow, kind, player)?,
    };
    Some(ObjectLocation {
        region,
        container: None,
    })
}

#[cold]
#[inline(never)]
fn resolve_shared_region(
    runtime: &super::game_instances::GameRuntime,
    flow: super::FlowId,
    kind: ZoneKind,
    slot: usize,
) -> Option<super::RegionId> {
    let found = scan_region(runtime, flow, kind, None)?;
    runtime.indexes.shared_regions.set(slot, found);
    Some(found)
}

#[cold]
#[inline(never)]
fn resolve_player_region(
    runtime: &super::game_instances::GameRuntime,
    flow: super::FlowId,
    kind: ZoneKind,
    player: PlayerId,
) -> Option<super::RegionId> {
    if let Some(state) = runtime.state.players.get(&player) {
        runtime.indexes.player_regions.set(player, state.regions);
        let id = match kind {
            ZoneKind::Library => state.regions.library,
            ZoneKind::Hand => state.regions.hand,
            ZoneKind::Graveyard => state.regions.graveyard,
            _ => unreachable!("matched player-owned zone kind"),
        };
        if runtime.state.regions.get(id).is_some_and(|region| {
            region.kind == kind && region.scope == RegionScope::Player(player)
        }) {
            return Some(id);
        }
    }
    scan_region(runtime, flow, kind, Some(player))
}

#[cold]
#[inline(never)]
fn scan_region(
    runtime: &super::game_instances::GameRuntime,
    flow: super::FlowId,
    kind: ZoneKind,
    player: Option<PlayerId>,
) -> Option<super::RegionId> {
    runtime.state.regions.iter().find_map(|(id, region)| {
        let scope_matches = match (region.scope, player) {
            (RegionScope::Player(actual), Some(expected)) => actual == expected,
            (RegionScope::Shared, None) => true,
            (RegionScope::Flow(actual), None) => actual == flow,
            _ => false,
        };
        (region.kind == kind && scope_matches).then_some(id)
    })
}

#[inline]
fn objects_in_runtime(
    runtime: &super::game_instances::GameRuntime,
    flow: super::FlowId,
    location: ObjectLocation,
) -> Option<&[ObjectId]> {
    let region = runtime.state.regions.get(location.region)?;
    if matches!(region.scope, RegionScope::Flow(region_flow) if region_flow != flow) {
        return None;
    }
    match location.container {
        Some(container) => Some(&region.containers.get(container)?.objects),
        None => Some(&region.loose_objects),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowAccessError {
    MissingGame(GameInstanceId),
    MissingFlow(FlowAddress),
}

impl std::fmt::Display for FlowAccessError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingGame(game) => write!(formatter, "missing game instance {game:?}"),
            Self::MissingFlow(address) => write!(formatter, "missing game flow {address:?}"),
        }
    }
}

impl std::error::Error for FlowAccessError {}
