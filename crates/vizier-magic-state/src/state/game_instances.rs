//! Live game storage and historical topology retained after retirement.

use std::sync::Arc;

use vizier_core::{ArenaError, DenseArena, EventSeq, PlayerId};

use super::{
    EndReason, FlowId, GameInstanceId, GameInstanceKey, GameInstanceState, GameInstanceStatus,
    PlayerOutcome, RegionContainerId, RegionId, RegionKey, RegionScope, SuspendedParent, TeamId,
    TurnId, ZoneKind,
};

/// A retired game has historical identity, but no gameplay state or execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameInstanceHistory {
    pub id: GameInstanceId,
    pub parent: SuspendedParent,
    pub completed_at: EventSeq,
    pub retired_at: EventSeq,
    pub outcomes: Vec<PlayerOutcome>,
    pub reason: EndReason,
    pub players: Vec<PlayerId>,
    pub teams: Vec<TeamId>,
    pub regions: DenseArena<RegionKey, HistoricalRegion>,
    pub flows: Vec<HistoricalFlow>,
    #[doc(hidden)]
    pub record_payloads: super::GameRecordStore,
}

/// Flow identity and the upper bound for historical turn references.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoricalFlow {
    pub id: FlowId,
    pub last_turn: TurnId,
}

/// Zone identity needed to validate historical object locations, without cards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoricalRegion {
    pub kind: ZoneKind,
    pub scope: RegionScope,
    pub containers: Vec<RegionContainerId>,
}

impl GameInstanceHistory {
    fn from_completed(game: &GameInstanceState, retired_at: EventSeq) -> Option<Self> {
        let GameInstanceStatus::Complete {
            event,
            outcomes,
            reason,
        } = &game.status
        else {
            return None;
        };
        Some(Self {
            record_payloads: super::GameRecordStore::default(),
            id: game.id,
            parent: game.parent.clone()?,
            completed_at: *event,
            retired_at,
            outcomes: outcomes.clone(),
            reason: *reason,
            players: game.players.keys().copied().collect(),
            teams: game.teams.keys().copied().collect(),
            regions: DenseArena::from_values(
                game.regions
                    .values()
                    .iter()
                    .map(|region| HistoricalRegion {
                        kind: region.kind,
                        scope: region.scope,
                        containers: region.containers.iter().map(|(id, _)| id).collect(),
                    })
                    .collect(),
            )?,
            flows: game
                .flows
                .iter()
                .map(|(id, flow)| HistoricalFlow {
                    id,
                    last_turn: flow.turn.turn,
                })
                .collect(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameInstanceRecord {
    Live(Arc<GameRuntime>),
    Retired(GameInstanceHistory),
}

/// Owns the live game payload. Trusted adapters expose only its topology.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameRuntime {
    #[doc(hidden)]
    pub state: GameInstanceState,
    #[doc(hidden)]
    pub indexes: super::game_indexes::GameIndexes,
    #[doc(hidden)]
    pub records: super::GameRecordStore,
    #[doc(hidden)]
    pub objects:
        super::game_entity_store::GameEntityStore<vizier_core::ObjectKey, super::ObjectState>,
    #[doc(hidden)]
    pub effects: super::game_entity_store::GameEntityStore<super::EffectKey, super::EffectState>,
    #[doc(hidden)]
    pub relations:
        super::game_entity_store::GameEntityStore<super::RelationKey, super::RelationState>,
}

impl GameRuntime {
    #[must_use]
    #[inline]
    pub const fn state(&self) -> &GameInstanceState {
        &self.state
    }
}

impl GameInstanceRecord {
    #[doc(hidden)]
    #[must_use]
    #[inline]
    pub fn live(state: GameInstanceState) -> Self {
        Self::Live(Arc::new(GameRuntime {
            records: super::GameRecordStore::default(),
            indexes: super::game_indexes::GameIndexes::default(),
            objects: super::game_entity_store::GameEntityStore::new(state.id),
            effects: super::game_entity_store::GameEntityStore::new(state.id),
            relations: super::game_entity_store::GameEntityStore::new(state.id),
            state,
        }))
    }

    #[must_use]
    #[inline]
    pub fn id(&self) -> GameInstanceId {
        match self {
            Self::Live(game) => game.state.id,
            Self::Retired(history) => history.id,
        }
    }

    #[must_use]
    #[inline]
    pub fn parent(&self) -> Option<&SuspendedParent> {
        match self {
            Self::Live(game) => game.state.parent.as_ref(),
            Self::Retired(history) => Some(&history.parent),
        }
    }

    #[must_use]
    #[inline]
    pub fn status(&self) -> GameInstanceStatus {
        match self {
            Self::Live(game) => game.state.status.clone(),
            Self::Retired(history) => GameInstanceStatus::Retired {
                event: history.retired_at,
            },
        }
    }
}

/// Gameplay access excludes retired games. Serialization can inspect records.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GameInstances {
    records: DenseArena<GameInstanceKey, GameInstanceRecord>,
}

pub(super) struct PreparedGameRetirement {
    history: GameInstanceHistory,
    live_records: Vec<super::RecordId>,
}

pub(super) struct RetiredGameRuntime {
    runtime: Arc<GameRuntime>,
    live_records: Vec<super::RecordId>,
}

impl GameInstances {
    #[must_use]
    #[inline]
    pub fn new() -> Self {
        Self {
            records: DenseArena::new(),
        }
    }

    #[doc(hidden)]
    #[must_use]
    #[inline]
    pub fn from_records(records: Vec<GameInstanceRecord>) -> Option<Self> {
        Some(Self {
            records: DenseArena::from_values(records)?,
        })
    }

    /// Appends a live game. Domain validation checks its topology and status.
    ///
    /// # Errors
    /// Returns the arena capacity error if no further identity is available.
    #[inline]
    pub fn insert(&mut self, game: GameInstanceState) -> Result<GameInstanceId, ArenaError> {
        self.records.insert(GameInstanceRecord::live(game))
    }

    #[must_use]
    #[inline]
    pub fn get(&self, id: GameInstanceId) -> Option<&GameInstanceState> {
        match self.records.get(id)? {
            GameInstanceRecord::Live(game) => Some(&game.state),
            GameInstanceRecord::Retired(_) => None,
        }
    }

    #[must_use]
    #[inline]
    pub fn get_mut(&mut self, id: GameInstanceId) -> Option<&mut GameInstanceState> {
        match self.records.get_mut(id)? {
            GameInstanceRecord::Live(game) => Some(&mut Arc::make_mut(game).state),
            GameInstanceRecord::Retired(_) => None,
        }
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (GameInstanceId, &GameInstanceState)> {
        let rows = self.records.iter();
        #[cfg(feature = "scan-profiling")]
        let rows = super::scan_profile::track(
            rows,
            "game_instances",
            super::scan_profile::Scope::Match,
            super::scan_profile::Rows::Instance,
        );
        rows.filter_map(|(id, record)| match record {
            GameInstanceRecord::Live(game) => Some((id, &game.state)),
            GameInstanceRecord::Retired(_) => None,
        })
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (GameInstanceId, &mut GameInstanceState)> {
        let rows = self.records.iter_mut();
        #[cfg(feature = "scan-profiling")]
        let rows = super::scan_profile::track(
            rows,
            "game_instances_mut",
            super::scan_profile::Scope::Match,
            super::scan_profile::Rows::Instance,
        );
        rows.filter_map(|(id, record)| match record {
            GameInstanceRecord::Live(game) => Some((id, &mut Arc::make_mut(game).state)),
            GameInstanceRecord::Retired(_) => None,
        })
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn values(&self) -> impl Iterator<Item = &GameInstanceState> {
        self.iter().map(|(_, game)| game)
    }

    /// Counts allocated identities, including retired games; IDs are not reused.
    #[must_use]
    #[inline]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    #[must_use]
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    #[doc(hidden)]
    #[must_use]
    #[inline]
    pub fn records(&self) -> &DenseArena<GameInstanceKey, GameInstanceRecord> {
        &self.records
    }

    #[must_use]
    #[inline]
    pub fn record(&self, id: GameInstanceId) -> Option<&GameInstanceRecord> {
        self.records.get(id)
    }

    #[inline]
    pub fn record_mut(&mut self, id: GameInstanceId) -> Option<&mut GameInstanceRecord> {
        self.records.get_mut(id)
    }

    #[inline]
    pub fn rollback_insert(&mut self, id: GameInstanceId) -> Option<GameInstanceRecord> {
        self.records.rollback_insert(id)
    }

    pub(super) fn prepare_retirement(
        &self,
        id: GameInstanceId,
        event: EventSeq,
    ) -> Option<PreparedGameRetirement> {
        let runtime = self.runtime(id)?;
        if !runtime.relations.is_empty()
            || !runtime.effects.is_empty()
            || !runtime.objects.is_empty()
        {
            return None;
        }
        Some(PreparedGameRetirement {
            history: GameInstanceHistory::from_completed(self.get(id)?, event)?,
            live_records: runtime
                .records
                .entries
                .iter()
                .filter(|record| record.status == super::RecordStatus::Live)
                .map(|record| record.id)
                .collect(),
        })
    }

    pub(super) fn retire(&mut self, prepared: PreparedGameRetirement) -> RetiredGameRuntime {
        let retired_at = prepared.history.retired_at;
        let record = self
            .records
            .get_mut(prepared.history.id)
            .expect("prepared retirement retains game identity");
        let GameInstanceRecord::Live(mut runtime) =
            std::mem::replace(record, GameInstanceRecord::Retired(prepared.history))
        else {
            unreachable!("retirement preparation requires a live runtime")
        };
        let mut records = std::mem::take(&mut Arc::make_mut(&mut runtime).records);
        for record in &mut records.entries {
            record.status.retire(retired_at);
        }
        let GameInstanceRecord::Retired(history) = record else {
            unreachable!("exchanged history")
        };
        history.record_payloads = records;
        RetiredGameRuntime {
            runtime,
            live_records: prepared.live_records,
        }
    }

    pub(super) fn restore_live(&mut self, undo: RetiredGameRuntime) {
        let id = undo.runtime.state.id;
        let record = self
            .records
            .get_mut(id)
            .expect("journal retains game identity");
        let GameInstanceRecord::Retired(history) =
            std::mem::replace(record, GameInstanceRecord::Live(undo.runtime))
        else {
            unreachable!("journal restores retired runtime")
        };
        let GameInstanceRecord::Live(runtime) = record else {
            unreachable!("restored runtime")
        };
        let runtime = Arc::make_mut(runtime);
        runtime.records = history.record_payloads;
        for record in &mut runtime.records.entries {
            if undo.live_records.binary_search(&record.id).is_ok() {
                record.status = super::RecordStatus::Live;
            }
        }
    }

    #[inline]
    pub fn runtime(&self, id: GameInstanceId) -> Option<&GameRuntime> {
        match self.records.get(id)? {
            GameInstanceRecord::Live(game) => Some(game),
            GameInstanceRecord::Retired(_) => None,
        }
    }

    pub(super) fn live_runtimes(&self) -> impl Iterator<Item = &GameRuntime> {
        self.records
            .values()
            .iter()
            .filter_map(|record| match record {
                GameInstanceRecord::Live(runtime) => Some(runtime.as_ref()),
                GameInstanceRecord::Retired(_) => None,
            })
    }

    /// A copy with every live runtime's derived indexes dropped: what a
    /// record carries, since an index is a cache and not state.
    pub(super) fn without_indexes(&self) -> Self {
        let mut copy = self.clone();
        for (_, record) in copy.records.iter_mut() {
            if let GameInstanceRecord::Live(runtime) = record {
                Arc::make_mut(runtime).indexes = super::game_indexes::GameIndexes::default();
            }
        }
        copy
    }

    pub(super) fn runtime_mut(&mut self, id: GameInstanceId) -> Option<&mut GameRuntime> {
        match self.records.get_mut(id)? {
            GameInstanceRecord::Live(game) => Some(Arc::make_mut(game)),
            GameInstanceRecord::Retired(_) => None,
        }
    }

    #[cfg(any(test, feature = "performance-harness", feature = "test-support"))]
    pub(super) fn runtimes_mut(&mut self) -> impl Iterator<Item = &mut GameRuntime> {
        self.records
            .iter_mut()
            .filter_map(|(_, record)| match record {
                GameInstanceRecord::Live(runtime) => Some(Arc::make_mut(runtime)),
                GameInstanceRecord::Retired(_) => None,
            })
    }

    pub(super) fn has_player(&self, game: GameInstanceId, player: PlayerId) -> bool {
        match self.record(game) {
            Some(GameInstanceRecord::Live(game)) => game.state.players.contains_key(&player),
            Some(GameInstanceRecord::Retired(history)) => history.players.contains(&player),
            None => false,
        }
    }

    pub(super) fn has_team(&self, game: GameInstanceId, team: TeamId) -> bool {
        match self.record(game) {
            Some(GameInstanceRecord::Live(game)) => game.state.teams.contains_key(&team),
            Some(GameInstanceRecord::Retired(history)) => history.teams.contains(&team),
            None => false,
        }
    }

    pub(super) fn has_flow(&self, game: GameInstanceId, flow: FlowId) -> bool {
        self.flow_turn(game, flow).is_some()
    }

    pub(super) fn flow_turn(&self, game: GameInstanceId, flow: FlowId) -> Option<TurnId> {
        match self.record(game)? {
            GameInstanceRecord::Live(game) => Some(game.state.flows.get(flow)?.turn.turn),
            GameInstanceRecord::Retired(history) => history
                .flows
                .iter()
                .find(|entry| entry.id == flow)
                .map(|entry| entry.last_turn),
        }
    }

    pub(super) fn region_kind(&self, game: GameInstanceId, region: RegionId) -> Option<ZoneKind> {
        match self.record(game)? {
            GameInstanceRecord::Live(game) => Some(game.state.regions.get(region)?.kind),
            GameInstanceRecord::Retired(history) => Some(history.regions.get(region)?.kind),
        }
    }

    pub(super) fn has_container(
        &self,
        game: GameInstanceId,
        region: RegionId,
        container: RegionContainerId,
    ) -> bool {
        match self.record(game) {
            Some(GameInstanceRecord::Live(game)) => game
                .state
                .regions
                .get(region)
                .is_some_and(|region| region.containers.get(container).is_some()),
            Some(GameInstanceRecord::Retired(history)) => history
                .regions
                .get(region)
                .is_some_and(|region| region.containers.contains(&container)),
            None => false,
        }
    }
}
