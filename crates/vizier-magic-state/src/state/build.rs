use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::sync::Arc;

use vizier_core::{
    ArenaError, CanonicalHasher, CheckedI64, DenseArena, EventSeq, GenerationalArena, Hash256,
    MatchId, PlayerId, RngAlgorithm, RngSnapshot, StateRevision,
};

use super::{
    DecisionAuthority, DesignationSet, EffectKey, ExecutionState, FlowAddress, FlowKey,
    FlowScheduler, FlowStatus, GameFlowState, GameInstanceState, GameInstanceStatus,
    InfluenceSnapshot, KnowledgeState, MTG_EVENT_CODEC_VERSION, MTG_STATE_CODEC_VERSION,
    MTG_STATE_HASH_PROFILE, MagicState, MatchHeader, MatchStatus, OwnerBindingKey,
    ParticipantState, PhaseKind, PlayerParticipation, PlayerRegions, PlayerState, PlayerTurnUsage,
    PriorityState, RegionKey, RegionOrder, RegionScope, RegionState, RelationKey, RuleTag, SeatId,
    SeatState, StackState, StepKind, TeamId, TeamParticipation, TeamState, Timestamp,
    TransactionId, TurnId, TurnMachineState, ViewerKnowledge, VisibilityPolicy, ZoneKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerTopology {
    pub seat: SeatId,
    pub player: PlayerId,
    pub starting_life: CheckedI64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamTopology {
    pub team: TeamId,
    pub members: Vec<PlayerId>,
    pub shared_life: Option<CheckedI64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopologyDescriptor {
    pub players: Vec<PlayerTopology>,
    pub teams: Vec<TeamTopology>,
    pub active_player: PlayerId,
    pub enabled_shared_zones: BTreeSet<ZoneKind>,
}

impl TopologyDescriptor {
    #[must_use]
    pub fn standard_two_player(players: [PlayerId; 2], starting_life: CheckedI64) -> Self {
        Self {
            players: players
                .into_iter()
                .zip([SeatId(0), SeatId(1)])
                .map(|(player, seat)| PlayerTopology {
                    seat,
                    player,
                    starting_life,
                })
                .collect(),
            teams: Vec::new(),
            active_player: players[0],
            enabled_shared_zones: BTreeSet::from([
                ZoneKind::Battlefield,
                ZoneKind::Exile,
                ZoneKind::Command,
            ]),
        }
    }
}

impl MatchHeader {
    /// Public format pins whose topology and rules are owned by this engine.
    pub fn has_builtin_format(&self) -> bool {
        ["standard-magic", "cardpack-playtest", "ante-magic"]
            .into_iter()
            .any(|format| self.format_hash == labeled_hash(b"vizier-format-v1", format))
    }

    #[must_use]
    pub fn standard(
        match_id: MatchId,
        ruleset_hash: Hash256,
        cardpack_hash: Hash256,
        rng_algorithm: RngAlgorithm,
    ) -> Self {
        Self {
            match_id,
            root_game: super::GameInstanceId::from_index(0),
            engine_build: labeled_hash(b"vizier-engine-build-v1", env!("CARGO_PKG_VERSION")),
            ruleset_hash,
            cardpack_hash,
            format_hash: labeled_hash(b"vizier-format-v1", "standard-magic"),
            extension_hashes: Vec::new(),
            rng_algorithm,
            state_codec_version: MTG_STATE_CODEC_VERSION,
            event_codec_version: MTG_EVENT_CODEC_VERSION,
            state_hash_profile: MTG_STATE_HASH_PROFILE,
        }
    }

    #[must_use]
    pub fn playtest(
        match_id: MatchId,
        ruleset_hash: Hash256,
        cardpack_hash: Hash256,
        rng_algorithm: RngAlgorithm,
    ) -> Self {
        let mut header = Self::standard(match_id, ruleset_hash, cardpack_hash, rng_algorithm);
        header.format_hash = labeled_hash(b"vizier-format-v1", "cardpack-playtest");
        header
    }

    #[must_use]
    pub fn ante(
        match_id: MatchId,
        ruleset_hash: Hash256,
        cardpack_hash: Hash256,
        rng_algorithm: RngAlgorithm,
    ) -> Self {
        let mut header = Self::standard(match_id, ruleset_hash, cardpack_hash, rng_algorithm);
        header.format_hash = labeled_hash(b"vizier-format-v1", "ante-magic");
        header
    }
}

impl MagicState {
    /// Constructs an authoritative match from a validated topology descriptor.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid version pins, participant topology, format
    /// zones, random-state version, or arena allocation.
    pub fn new_match(
        header: MatchHeader,
        topology: &TopologyDescriptor,
        rng: RngSnapshot,
    ) -> Result<Self, BuildError> {
        validate_header(&header, rng)?;
        let mut instances = super::GameInstances::new();
        let expected_root = super::GameInstanceId::from_index(0);
        let (instance, flow) = GameInstanceState::new(expected_root, topology)?;
        let root_game = instances.insert(instance)?;
        if root_game != expected_root || header.root_game != root_game {
            return Err(BuildError::InvalidRoot);
        }
        let participants = participants(topology);
        Ok(Self {
            header,
            participants: Arc::new(participants),
            root_game,
            instances,
            components: Arc::new(super::ComponentStore::new()),
            owner_bindings: Arc::new(DenseArena::<OwnerBindingKey, _>::new()),
            object_directory: super::GameEntityDirectory::<vizier_core::ObjectKey>::new(),
            effect_directory: super::GameEntityDirectory::<EffectKey>::new(),
            relation_directory: super::GameEntityDirectory::<RelationKey>::new(),
            last_known: Arc::new(super::LastKnownStore::default()),
            record_schemas: Arc::new(BTreeMap::new()),
            record_directory: super::GameRecordDirectory::default(),
            scheduler: FlowScheduler {
                active: FlowAddress {
                    game: root_game,
                    flow,
                },
                runnable: VecDeque::from([FlowAddress {
                    game: root_game,
                    flow,
                }])
                .into(),
                current: None,
                next_ticket: 2,
            },
            revision: StateRevision(0),
            next_event: EventSeq(1),
            next_transaction: TransactionId(1),
            next_timestamp: Timestamp(1),
            next_trigger: super::TriggerId(1),
            rng,
            event_chain_hash: Hash256::ZERO,
            status: MatchStatus::InProgress,
            memo_epoch: super::MemoEpoch::fresh(),
        })
    }

    /// Constructs the standard empty two-player topology used by focused state
    /// tests and embedders that do not supply a cardpack.
    ///
    /// # Errors
    ///
    /// Returns an error when players are equal or initial allocation fails.
    pub fn new_two_player(
        match_id: MatchId,
        players: [PlayerId; 2],
        rng: RngSnapshot,
    ) -> Result<Self, BuildError> {
        let content_hash = labeled_hash(b"vizier-test-content-v1", "empty");
        let header = MatchHeader::standard(match_id, content_hash, content_hash, rng.algorithm());
        let topology = TopologyDescriptor::standard_two_player(players, CheckedI64::new(20));
        Self::new_match(header, &topology, rng)
    }
}

impl GameInstanceState {
    /// Builds fresh zones, players, knowledge, and a first flow for a game.
    /// The caller inserts this value through the match's committed-event path.
    ///
    /// # Errors
    ///
    /// Rejects invalid topology or arena allocation; no existing game is changed.
    pub fn new(
        game: super::GameInstanceId,
        topology: &TopologyDescriptor,
    ) -> Result<(Self, super::FlowId), BuildError> {
        validate_topology(topology)?;
        Ok(build_instance(game, topology)?)
    }
}

fn labeled_hash(domain: &'static [u8], value: &str) -> Hash256 {
    let mut hash = CanonicalHasher::new(domain);
    hash.bytes(value.as_bytes());
    hash.finish()
}

fn validate_header(header: &MatchHeader, rng: RngSnapshot) -> Result<(), BuildError> {
    if header.root_game != super::GameInstanceId::from_index(0)
        || header.state_codec_version != MTG_STATE_CODEC_VERSION
        || header.event_codec_version != MTG_EVENT_CODEC_VERSION
        || header.state_hash_profile != MTG_STATE_HASH_PROFILE
    {
        return Err(BuildError::InvalidHeader);
    }
    if header.rng_algorithm != rng.algorithm() {
        return Err(BuildError::RngVersionMismatch);
    }
    if !header
        .extension_hashes
        .windows(2)
        .all(|pair| pair[0] < pair[1])
    {
        return Err(BuildError::InvalidHeader);
    }
    Ok(())
}

fn validate_topology(topology: &TopologyDescriptor) -> Result<(), BuildError> {
    if topology.players.len() < 2 {
        return Err(BuildError::InvalidPlayerCount);
    }
    let mut seats = BTreeSet::new();
    let mut players = BTreeSet::new();
    for player in &topology.players {
        if !seats.insert(player.seat) {
            return Err(BuildError::DuplicateSeat);
        }
        if !players.insert(player.player) {
            return Err(BuildError::DuplicatePlayer);
        }
        if player.starting_life.get() <= 0 {
            return Err(BuildError::InvalidStartingLife);
        }
    }
    if !players.contains(&topology.active_player) {
        return Err(BuildError::InvalidActivePlayer);
    }
    validate_teams(&topology.teams, &players)?;
    if topology.enabled_shared_zones.iter().any(|zone| {
        !matches!(
            zone,
            ZoneKind::Battlefield | ZoneKind::Exile | ZoneKind::Command | ZoneKind::Ante
        )
    }) {
        return Err(BuildError::InvalidSharedZone);
    }
    Ok(())
}

fn validate_teams(teams: &[TeamTopology], players: &BTreeSet<PlayerId>) -> Result<(), BuildError> {
    let mut team_ids = BTreeSet::new();
    let mut assigned = BTreeSet::new();
    for team in teams {
        if !team_ids.insert(team.team) || team.members.is_empty() {
            return Err(BuildError::InvalidTeam);
        }
        let mut members = BTreeSet::new();
        for member in &team.members {
            if !players.contains(member) || !members.insert(*member) || !assigned.insert(*member) {
                return Err(BuildError::InvalidTeam);
            }
        }
        if team.shared_life.is_some_and(|life| life.get() <= 0) {
            return Err(BuildError::InvalidStartingLife);
        }
    }
    Ok(())
}

fn participants(topology: &TopologyDescriptor) -> ParticipantState {
    let mut seats = topology
        .players
        .iter()
        .map(|entry| SeatState {
            seat: entry.seat,
            player: entry.player,
        })
        .collect::<Vec<_>>();
    seats.sort_by_key(|seat| seat.seat);
    ParticipantState { seats }
}

fn build_instance(
    game: super::GameInstanceId,
    topology: &TopologyDescriptor,
) -> Result<(GameInstanceState, super::FlowId), ArenaError> {
    let mut regions = DenseArena::new();
    let mut player_states = BTreeMap::new();
    for player in &topology.players {
        let player_regions = add_player_regions(&mut regions, player.player)?;
        player_states.insert(
            player.player,
            new_player(
                player.player,
                player.starting_life,
                player_regions,
                topology.players.len() > 2,
            ),
        );
    }
    add_shared_regions(&mut regions, &topology.enabled_shared_zones)?;
    let players = topology
        .players
        .iter()
        .map(|entry| entry.player)
        .collect::<Vec<_>>();
    let teams = build_teams(&topology.teams);
    let (flows, flow) = add_root_flow(&mut regions, &players, &teams, topology.active_player)?;
    Ok((
        GameInstanceState {
            id: game,
            parent: None,
            status: GameInstanceStatus::Running,
            players: super::PlayerMap::from(player_states).into(),
            teams: teams.into(),
            player_ring: players.clone().into(),
            team_ring: topology
                .teams
                .iter()
                .map(|team| team.team)
                .collect::<Vec<_>>()
                .into(),
            decision_authority: players
                .iter()
                .map(|player| (*player, DecisionAuthority::SelfControlled))
                .collect::<BTreeMap<_, _>>()
                .into(),
            regions: regions.into(),
            flows: flows.into(),
            day_night: super::DayNight::Neither,
            dungeons: BTreeMap::new().into(),
            designations: DesignationSet::new().into(),
            knowledge: new_knowledge(game, &players).into(),
            execution: ExecutionState::Ready,
            rules_history: super::RulesHistory::default(),
            commander_history: super::commander::CommanderHistory::default().into(),
        },
        flow,
    ))
}

fn add_player_regions(
    regions: &mut DenseArena<RegionKey, RegionState>,
    player: PlayerId,
) -> Result<PlayerRegions, ArenaError> {
    Ok(PlayerRegions {
        library: add_region(regions, ZoneKind::Library, RegionScope::Player(player))?,
        hand: add_region(regions, ZoneKind::Hand, RegionScope::Player(player))?,
        graveyard: add_region(regions, ZoneKind::Graveyard, RegionScope::Player(player))?,
    })
}

fn add_region(
    regions: &mut DenseArena<RegionKey, RegionState>,
    kind: ZoneKind,
    scope: RegionScope,
) -> Result<super::RegionId, ArenaError> {
    let configuration = super::RegionConfiguration {
        kind,
        scope,
        order: region_order(kind),
        visibility: region_visibility(kind),
    };
    regions.insert_with(|id| configuration.empty_region(id))
}

fn add_shared_regions(
    regions: &mut DenseArena<RegionKey, RegionState>,
    zones: &BTreeSet<ZoneKind>,
) -> Result<(), ArenaError> {
    for zone in zones {
        add_region(regions, *zone, RegionScope::Shared)?;
    }
    Ok(())
}

fn add_root_flow(
    regions: &mut DenseArena<RegionKey, RegionState>,
    players: &[PlayerId],
    teams: &BTreeMap<TeamId, TeamState>,
    active_player: PlayerId,
) -> Result<(GenerationalArena<FlowKey, GameFlowState>, super::FlowId), ArenaError> {
    let mut flows = GenerationalArena::new();
    let flow = flows.insert_with(|id| new_flow(id, players, teams, active_player))?;
    let stack_region = add_region(regions, ZoneKind::Stack, RegionScope::Flow(flow))?;
    flows.get_mut(flow).ok_or(ArenaError::Vacant)?.stack.region = stack_region;
    Ok((flows, flow))
}

fn new_flow(
    flow: super::FlowId,
    players: &[PlayerId],
    teams: &BTreeMap<TeamId, TeamState>,
    active_player: PlayerId,
) -> GameFlowState {
    GameFlowState {
        id: flow,
        status: FlowStatus::Runnable { ticket: 1 },
        turn: TurnMachineState {
            turn: TurnId(1),
            ordinal: 1,
            started_at: Timestamp(1),
            player_turn_starts: BTreeMap::from([(active_player, Timestamp(1))]).into(),
            player_upkeep_starts: std::sync::Arc::default(),
            previous_player_upkeep_starts: std::sync::Arc::default(),
            player: super::TurnPlayer::Active(active_player),
            normal_turn_player: active_player,
            phase: PhaseKind::Beginning,
            step: Some(StepKind::Untap),
            step_ordinal: 1,
            cleanup_iteration: 0,
            past_second_main: false,
            schedule: None,
        },
        stack: StackState {
            region: super::RegionId::from_index(u32::MAX),
            resolving: None,
            resolving_since: None,
            resolving_draw_floor: None,
            illegal_slots: Vec::new(),
        },
        priority: PriorityState::Unavailable,
        combat: None,
        pending_triggers: VecDeque::new(),
        influence: InfluenceSnapshot {
            players: players.iter().copied().collect(),
            teams: teams.keys().copied().collect(),
            policy: RuleTag(0),
            captured_at: StateRevision(0),
        }
        .into(),
    }
}

fn build_teams(teams: &[TeamTopology]) -> BTreeMap<TeamId, TeamState> {
    teams
        .iter()
        .map(|team| {
            (
                team.team,
                TeamState {
                    id: team.team,
                    members: team.members.clone(),
                    participation: TeamParticipation::Playing,
                    starting_shared_life: team.shared_life,
                    shared_life: team.shared_life,
                    counters: BTreeMap::new(),
                    designations: Vec::new(),
                },
            )
        })
        .collect()
}

fn new_player(
    player: PlayerId,
    life: CheckedI64,
    regions: PlayerRegions,
    multiplayer: bool,
) -> PlayerState {
    PlayerState {
        speed: super::PlayerSpeed::default(),
        id: player,
        participation: PlayerParticipation::Playing,
        starting_life: life,
        life,
        counters: BTreeMap::new(),
        designations: Vec::new(),
        unlimited_mana: false,
        mana: Vec::new(),
        regions,
        outside_game: Vec::new(),
        turn_usage: PlayerTurnUsage {
            turn: TurnId(1),
            lands_played: CheckedI64::ZERO,
            cards_drawn: CheckedI64::ZERO,
            drew_in_draw_step: false,
            would_draw: false,
            spells_cast: CheckedI64::ZERO,
            previous_turn_spells_cast: CheckedI64::ZERO,
            nonhand_spells_cast: CheckedI64::ZERO,
            qualified_spells_cast: [CheckedI64::ZERO;
                vizier_content_magic::SpellCastQualifier::ALL.len()],
            attacks_declared: CheckedI64::ZERO,
        },
        failed_draw_attempts: 0,
        opening_hand: super::OpeningHandState::new(7, u32::from(multiplayer)),
    }
}

fn new_knowledge(game: super::GameInstanceId, players: &[PlayerId]) -> KnowledgeState {
    KnowledgeState {
        viewers: players
            .iter()
            .enumerate()
            .map(|(index, player)| {
                (
                    *player,
                    ViewerKnowledge {
                        controlled_player_grants: vec![super::ControlledPlayerKnowledgeGrant {
                            id: super::KnowledgeGrantId(
                                u64::try_from(index).expect("player count fits in u64"),
                            ),
                            game,
                            player: *player,
                            source: super::RulesSource::Rule(RuleTag(103)),
                            created_at: Timestamp(0),
                            duration: super::Duration::Permanent,
                        }],
                        object_grants: Vec::new(),
                        component_grants: Vec::new(),
                        region_grants: Vec::new(),
                    },
                )
            })
            .collect(),
    }
}

const fn region_order(kind: ZoneKind) -> RegionOrder {
    match kind {
        ZoneKind::Library | ZoneKind::Graveyard | ZoneKind::Stack => RegionOrder::TopAtEnd,
        ZoneKind::Hand
        | ZoneKind::Battlefield
        | ZoneKind::Exile
        | ZoneKind::Command
        | ZoneKind::Ante => RegionOrder::Unordered,
    }
}

const fn region_visibility(kind: ZoneKind) -> VisibilityPolicy {
    match kind {
        ZoneKind::Library => VisibilityPolicy::Hidden,
        ZoneKind::Hand => VisibilityPolicy::OwnerOnly,
        ZoneKind::Graveyard
        | ZoneKind::Battlefield
        | ZoneKind::Stack
        | ZoneKind::Exile
        | ZoneKind::Command
        | ZoneKind::Ante => VisibilityPolicy::Public,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    Arena(ArenaError),
    DuplicatePlayer,
    DuplicateSeat,
    InvalidActivePlayer,
    InvalidHeader,
    InvalidPlayerCount,
    InvalidRoot,
    InvalidSharedZone,
    InvalidStartingLife,
    InvalidTeam,
    RngVersionMismatch,
}

impl From<ArenaError> for BuildError {
    fn from(error: ArenaError) -> Self {
        Self::Arena(error)
    }
}

impl fmt::Display for BuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "MTG match construction failed: {self:?}")
    }
}

impl std::error::Error for BuildError {}

#[cfg(test)]
mod tests {
    use vizier_core::{DeterministicRng, ValidateDomain};

    use super::*;

    fn state(topology: &TopologyDescriptor) -> MagicState {
        let match_id = MatchId([7; 16]);
        let rng = DeterministicRng::new(match_id, [8; 32], 0).snapshot();
        let content = labeled_hash(b"topology-test-v1", "content");
        MagicState::new_match(
            MatchHeader::standard(match_id, content, content, rng.algorithm()),
            topology,
            rng,
        )
        .expect("valid topology")
    }

    fn players(count: u32) -> Vec<PlayerTopology> {
        (0..count)
            .map(|index| PlayerTopology {
                seat: SeatId(index),
                player: PlayerId(index + 1),
                starting_life: CheckedI64::new(20),
            })
            .collect()
    }

    #[test]
    fn arbitrary_player_counts_and_format_zones_are_canonical() {
        let mut hashes = BTreeSet::new();
        for count in [2, 3, 4] {
            let state = state(&TopologyDescriptor {
                players: players(count),
                teams: Vec::new(),
                active_player: PlayerId(1),
                enabled_shared_zones: BTreeSet::from([ZoneKind::Battlefield, ZoneKind::Exile]),
            });
            state.validate().expect("valid state");
            let root = state.instances.get(state.root_game).expect("root");
            assert_eq!(root.players.len(), usize::try_from(count).expect("count"));
            assert!(root.regions.values().iter().all(|region| {
                region.kind != ZoneKind::Ante && region.kind != ZoneKind::Command
            }));
            hashes.insert(state.canonical_hash());
        }
        assert_eq!(hashes.len(), 3);
    }

    #[test]
    fn team_topology_and_departure_preserve_ring_order() {
        let mut state = state(&TopologyDescriptor {
            players: players(4),
            teams: vec![
                TeamTopology {
                    team: TeamId(1),
                    members: vec![PlayerId(1), PlayerId(3)],
                    shared_life: Some(CheckedI64::new(30)),
                },
                TeamTopology {
                    team: TeamId(2),
                    members: vec![PlayerId(2), PlayerId(4)],
                    shared_life: Some(CheckedI64::new(30)),
                },
            ],
            active_player: PlayerId(1),
            enabled_shared_zones: BTreeSet::from([ZoneKind::Battlefield]),
        });
        let root = state.instances.get_mut(state.root_game).expect("root");
        let ring = root.player_ring.clone();
        root.players
            .get_mut(&PlayerId(2))
            .expect("player")
            .participation = PlayerParticipation::Left { event: EventSeq(1) };
        assert_eq!(root.player_ring, ring);
        state.validate().expect("departure is a tombstone");
    }

    #[test]
    fn every_frozen_header_field_changes_the_state_hash() {
        let base = state(&TopologyDescriptor::standard_two_player(
            [PlayerId(1), PlayerId(2)],
            CheckedI64::new(20),
        ));
        let base_hash = base.canonical_hash();
        let mut variants = Vec::new();
        for mutate in [
            |header: &mut MatchHeader| header.match_id = MatchId([9; 16]),
            |header: &mut MatchHeader| header.engine_build = Hash256([1; 32]),
            |header: &mut MatchHeader| header.ruleset_hash = Hash256([2; 32]),
            |header: &mut MatchHeader| header.cardpack_hash = Hash256([3; 32]),
            |header: &mut MatchHeader| header.format_hash = Hash256([4; 32]),
            |header: &mut MatchHeader| header.extension_hashes = vec![Hash256([5; 32])],
            |header: &mut MatchHeader| {
                header.state_codec_version.0 += 1;
            },
            |header: &mut MatchHeader| {
                header.event_codec_version.0 += 1;
            },
            |header: &mut MatchHeader| header.state_hash_profile += 1,
        ] {
            let mut variant = base.clone();
            mutate(&mut variant.header);
            variants.push(variant.canonical_hash());
        }
        assert!(variants.iter().all(|hash| *hash != base_hash));
        assert_eq!(variants.iter().copied().collect::<BTreeSet<_>>().len(), 9);
    }
}
