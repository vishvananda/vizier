#[path = "companion_setup.rs"]
mod companion_setup;
use std::collections::BTreeMap;
use std::sync::Arc;

use vizier_core::{
    ActorId, ClientCommandId, DeterministicRng, EventSeq, Hash256, MatchId, PlayerId,
    ValidateDomain,
};

use super::{MagicEngine, SetupError};
use crate::state::{
    CardComponentState, CardLikeRepresentation, CardSubstrate, ComponentArrangement,
    ComponentOrigin, ComponentOwner, DamageState, FaceOrientation, FaceState, GameInt, MagicState,
    MatchHeader, ObjectProvenance, ObjectRole, ObjectState, PermanentState, Representation,
    RuleTag, RulesSource, SeatId, Timestamp, TopologyDescriptor, ZoneKind,
};
use crate::{CardPack, DefinitionId};
use vizier_content_magic::{Layout, PermanentType};

/// Per-player hand-size rules at game setup. An omitted limit uses the
/// format's rules. Live effects may subsequently change the maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandSizeSetup {
    pub player: PlayerId,
    pub starting: Option<u8>,
    pub maximum: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SetupOptions<'a> {
    starting_player_chooser: Option<PlayerId>,
    semantic_opening: Option<&'a [(PlayerId, crate::state::OpeningHandState)]>,
    opening_hand: usize,
    hand_sizes: &'a [HandSizeSetup],
    opening_hands_kept: bool,
    unlimited_mana: bool,
    format_hash: Option<Hash256>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ShuffledSetupOptions<'a> {
    companions: Option<&'a super::CompanionSelection>,
    opening_ante: Option<(PlayerId, u32)>,
    opening_permanents: &'a [super::PinnedOpeningPermanent],
    opening_hand: usize,
    starting_life: [i64; 2],
    unlimited_mana: bool,
    ante: bool,
    format_hash: Option<Hash256>,
}

impl SetupOptions<'_> {
    fn opening_size(self, player: PlayerId) -> usize {
        self.hand_sizes
            .iter()
            .find(|setup| setup.player == player)
            .and_then(|setup| setup.starting)
            .map_or(self.opening_hand, usize::from)
    }
}

impl MagicEngine {
    /// Constructs a two-player game. Deck vectors are bottom-to-top.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid players, definitions, or arena capacity.
    pub fn new(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
    ) -> Result<Self, SetupError> {
        Self::new_with_opening_hands(match_id, rng_seed, pack, players, 0)
    }

    /// Constructs a game with a deterministic opening hand from each deck top.
    ///
    /// **The library is not shuffled.** The opening hand is the top of the
    /// deck vector as supplied, and `rng_seed` does not change it, so two
    /// games built from one decklist open identically. That is what a fixture
    /// wants and what a match does not: a harness that plays real decks
    /// through this constructor deals the same seven cards every game, and a
    /// list grouped by card name deals seven copies of one card. Shuffle the
    /// list first, or use
    /// [`new_shuffled_complete_match`](Self::new_shuffled_complete_match).
    ///
    /// # Errors
    ///
    /// Returns an error for invalid decks or an opening hand larger than a deck.
    pub fn new_with_opening_hands(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
        opening_hand: usize,
    ) -> Result<Self, SetupError> {
        Self::new_configured(match_id, rng_seed, pack, players, opening_hand, 20)
    }

    /// Constructs a game with setup-descriptor starting life.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid setup values or domain validation failure.
    ///
    /// # Panics
    ///
    /// Panics only if the base-state constructor violates its root game, flow,
    /// or region invariants.
    pub fn new_configured(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
        opening_hand: usize,
        starting_life: i64,
    ) -> Result<Self, SetupError> {
        if starting_life <= 0 {
            return Err(SetupError::StartingLifeNotPositive);
        }
        if players[0].0 == players[1].0 {
            return Err(SetupError::PlayersNotDistinct);
        }
        let topology = TopologyDescriptor::standard_two_player(
            [players[0].0, players[1].0],
            starting_life.into(),
        );
        Self::new_topology_configured(
            match_id,
            rng_seed,
            pack,
            &topology,
            players.into_iter().collect(),
            SetupOptions {
                starting_player_chooser: None,
                semantic_opening: None,
                hand_sizes: &[],
                opening_hand,
                opening_hands_kept: true,
                unlimited_mana: false,
                format_hash: None,
            },
        )
    }

    /// Constructs a game from an arbitrary validated player/team topology.
    /// Deck vectors are bottom-to-top and must cover every topology player
    /// exactly once.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid topology, duplicate or missing decks,
    /// unknown definitions, or an opening hand larger than a deck.
    pub fn new_with_topology(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        topology: &TopologyDescriptor,
        decks: Vec<(PlayerId, Vec<DefinitionId>)>,
        opening_hand: usize,
    ) -> Result<Self, SetupError> {
        Self::new_topology_configured(
            match_id,
            rng_seed,
            pack,
            topology,
            decks,
            SetupOptions {
                starting_player_chooser: None,
                semantic_opening: None,
                hand_sizes: &[],
                opening_hand,
                opening_hands_kept: true,
                unlimited_mana: false,
                format_hash: None,
            },
        )
    }

    /// Constructs a game from an arbitrary validated player/team topology and
    /// bounded outside-game card pools. Deck vectors and outside-game vectors
    /// must reference topology players.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid topology, duplicate or missing decks,
    /// unknown definitions, an unknown outside-game player, or an opening hand
    /// larger than a deck.
    pub fn new_with_topology_and_outside_game(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        topology: &TopologyDescriptor,
        decks: Vec<(PlayerId, Vec<DefinitionId>)>,
        outside_game: Vec<(PlayerId, Vec<DefinitionId>)>,
        opening_hand: usize,
    ) -> Result<Self, SetupError> {
        let mut engine = Self::new_topology_configured(
            match_id,
            rng_seed,
            pack,
            topology,
            decks,
            SetupOptions {
                starting_player_chooser: None,
                semantic_opening: None,
                hand_sizes: &[],
                opening_hand,
                opening_hands_kept: true,
                unlimited_mana: false,
                format_hash: None,
            },
        )?;
        for (player, definitions) in outside_game {
            engine.add_outside_game_cards(player, &definitions)?;
        }
        engine.state.validate().map_err(SetupError::State)?;
        engine.initial_state = crate::game::share_state(engine.state.clone());
        Ok(engine)
    }

    /// Constructs a rules-started match from an arbitrary validated topology.
    /// Players must keep their opening hands before the first upkeep.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid topology, duplicate or missing decks,
    /// unknown definitions, or an opening hand larger than a deck.
    pub fn new_complete_with_topology(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        topology: &TopologyDescriptor,
        decks: Vec<(PlayerId, Vec<DefinitionId>)>,
        opening_hand: usize,
    ) -> Result<Self, SetupError> {
        Self::new_topology_configured(
            match_id,
            rng_seed,
            pack,
            topology,
            decks,
            SetupOptions {
                starting_player_chooser: None,
                semantic_opening: None,
                hand_sizes: &[],
                opening_hand,
                opening_hands_kept: false,
                unlimited_mana: false,
                format_hash: None,
            },
        )
    }

    /// Constructs a rules-started ordered match with optional per-player starting
    /// and maximum hand sizes. Omitted sizes default to seven.
    ///
    /// # Errors
    /// Returns an error for invalid topology, duplicate or unknown opening-hand
    /// seats, invalid decks, or a starting hand larger than its deck.
    pub fn new_with_hand_sizes(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        topology: &TopologyDescriptor,
        decks: Vec<(PlayerId, Vec<DefinitionId>)>,
        hand_sizes: &[HandSizeSetup],
    ) -> Result<Self, SetupError> {
        Self::new_with_ordered_setup(match_id, rng_seed, pack, topology, decks, hand_sizes, None)
    }

    /// Prepare an ordered two-player game before either player draws a hand.
    ///
    /// # Errors
    /// Returns an error for invalid topology, chooser, hand sizes, or decks.
    pub fn new_with_starting_player_choice(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        topology: &TopologyDescriptor,
        decks: Vec<(PlayerId, Vec<DefinitionId>)>,
        hand_sizes: &[HandSizeSetup],
        chooser: PlayerId,
    ) -> Result<Self, SetupError> {
        if topology.players.len() != 2
            || !topology.players.iter().any(|seat| seat.player == chooser)
            || topology.enabled_shared_zones.contains(&ZoneKind::Ante)
        {
            return Err(SetupError::DeckTopologyMismatch);
        }
        Self::new_with_ordered_setup(
            match_id,
            rng_seed,
            pack,
            topology,
            decks,
            hand_sizes,
            Some(chooser),
        )
    }

    /// Place the fixture's designated physical commanders in the command zone.
    /// The fixture specifies the opening position directly.
    ///
    /// # Errors
    /// Returns an error for invalid deck or command-zone setup.
    ///
    /// # Panics
    /// Panics if adding a fixture card fails to register a physical card
    /// component in the command zone.
    pub fn new_with_fixture_commanders(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        topology: &TopologyDescriptor,
        decks: Vec<(PlayerId, Vec<DefinitionId>)>,
        hand_sizes: &[HandSizeSetup],
        commanders: &[(PlayerId, DefinitionId)],
    ) -> Result<Self, SetupError> {
        if !topology.enabled_shared_zones.contains(&ZoneKind::Command)
            || commanders.len() > super::MAXIMUM_LIVE_ARENA_ENTRIES
            || commanders
                .iter()
                .any(|(player, _)| !topology.players.iter().any(|seat| seat.player == *player))
        {
            return Err(SetupError::DeckTopologyMismatch);
        }
        let mut engine =
            Self::new_with_hand_sizes(match_id, rng_seed, pack, topology, decks, hand_sizes)?;
        let command = engine.location(ZoneKind::Command, None);
        for (slot, &(player, definition)) in commanders.iter().enumerate() {
            let slot = u32::try_from(slot).map_err(|_| SetupError::DeckTopologyMismatch)?;
            engine.add_setup_card(
                player,
                definition,
                command,
                ComponentOrigin::Scenario { slot },
                ObjectRole::ZoneCard,
            )?;
            let object = *engine
                .objects_in(command)
                .last()
                .expect("new command object");
            let component = engine
                .state
                .objects()
                .get(object)
                .and_then(|object| object.representation.card_like())
                .and_then(|card| card.components().first())
                .copied()
                .expect("commander has a physical component");
            let component = Arc::make_mut(&mut engine.state.components)
                .get_mut(component)
                .expect("existing card component");
            let occurrence =
                crate::state::DesignationOccurrenceId(u64::from(component.id.index()) + 1);
            component.designations = crate::state::commander::plan_designation(
                component,
                player,
                occurrence,
                Timestamp(0),
            )
            .ok_or(SetupError::DeckTopologyMismatch)?;
        }
        engine.state.validate().map_err(SetupError::State)?;
        engine.initial_state = super::share_state(engine.state.clone());
        Ok(engine)
    }

    fn new_with_ordered_setup(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        topology: &TopologyDescriptor,
        decks: Vec<(PlayerId, Vec<DefinitionId>)>,
        hand_sizes: &[HandSizeSetup],
        starting_player_chooser: Option<PlayerId>,
    ) -> Result<Self, SetupError> {
        for (idx, &setup) in hand_sizes.iter().enumerate() {
            if !topology
                .players
                .iter()
                .any(|seat| seat.player == setup.player)
                || hand_sizes[..idx]
                    .iter()
                    .any(|other| other.player == setup.player)
            {
                return Err(SetupError::DeckTopologyMismatch);
            }
        }
        Self::new_topology_configured(
            match_id,
            rng_seed,
            pack,
            topology,
            decks,
            SetupOptions {
                starting_player_chooser,
                semantic_opening: None,
                hand_sizes,
                opening_hand: 7,
                opening_hands_kept: false,
                unlimited_mana: false,
                format_hash: None,
            },
        )
    }

    /// Fresh semantic setup for an independently owned rules hypothesis. These
    /// are permitted opening-round facts, not a trusted continuation or journal.
    pub(in crate::game) fn new_with_semantic_opening(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        topology: &TopologyDescriptor,
        decks: Vec<(PlayerId, Vec<DefinitionId>)>,
        opening: &[(PlayerId, crate::state::OpeningHandState)],
    ) -> Result<Self, SetupError> {
        if opening.len() != topology.players.len()
            || opening
                .iter()
                .map(|(player, _)| *player)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != opening.len()
            || opening.iter().any(|(_, state)| !state.is_valid())
        {
            return Err(SetupError::OpeningHandExceedsDeck);
        }
        Self::new_topology_configured(
            match_id,
            rng_seed,
            pack,
            topology,
            decks,
            SetupOptions {
                starting_player_chooser: None,
                semantic_opening: Some(opening),
                hand_sizes: &[],
                opening_hand: 0,
                opening_hands_kept: opening.iter().all(|(_, state)| {
                    matches!(
                        state.status,
                        crate::state::OpeningHandStatus::Kept
                            | crate::state::OpeningHandStatus::PregameFinished
                    )
                }),
                unlimited_mana: false,
                format_hash: None,
            },
        )
    }

    /// A recipient root with independently hypothesized outside-game cards.
    /// Their definitions never come from the recipient graph's public count.
    pub(in crate::game) fn new_with_semantic_opening_and_outside_game(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        topology: &TopologyDescriptor,
        decks: Vec<(PlayerId, Vec<DefinitionId>)>,
        outside_game: Vec<(PlayerId, Vec<DefinitionId>)>,
        opening: &[(PlayerId, crate::state::OpeningHandState)],
    ) -> Result<Self, SetupError> {
        let mut engine =
            Self::new_with_semantic_opening(match_id, rng_seed, pack, topology, decks, opening)?;
        for (player, definitions) in outside_game {
            engine.add_outside_game_cards(player, &definitions)?;
        }
        engine.state.validate().map_err(SetupError::State)?;
        engine.initial_state = crate::game::share_state(engine.state.clone());
        Ok(engine)
    }

    fn new_topology_configured(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        topology: &TopologyDescriptor,
        decks: Vec<(PlayerId, Vec<DefinitionId>)>,
        options: SetupOptions<'_>,
    ) -> Result<Self, SetupError> {
        // A semantic root supplies its current in-game physical inventory,
        // which can include a card brought in from outside the game. Ante
        // admission applies to a starting main deck at match creation.
        let decks = validate_decks(&pack, topology, decks, options)?;
        let rng = DeterministicRng::new(match_id, rng_seed, 0).snapshot();
        let mut header = if options.unlimited_mana {
            MatchHeader::playtest(
                match_id,
                pack.ruleset().hash(),
                pack.canonical_hash(),
                rng.algorithm(),
            )
        } else if topology.enabled_shared_zones.contains(&ZoneKind::Ante) {
            MatchHeader::ante(
                match_id,
                pack.ruleset().hash(),
                pack.canonical_hash(),
                rng.algorithm(),
            )
        } else {
            MatchHeader::standard(
                match_id,
                pack.ruleset().hash(),
                pack.canonical_hash(),
                rng.algorithm(),
            )
        };
        if let Some(format_hash) = options.format_hash {
            header.format_hash = format_hash;
        }
        let mut state = MagicState::new_match(header, topology, rng).map_err(SetupError::Build)?;
        for player in state
            .instances
            .get_mut(state.active_game_id())
            .expect("root game")
            .players
            .values_mut()
        {
            player.unlimited_mana = options.unlimited_mana;
            if let Some(opening) = options.semantic_opening {
                player.opening_hand = opening
                    .iter()
                    .find(|(id, _)| *id == player.id)
                    .map(|(_, state)| *state)
                    .filter(|state| state.is_valid())
                    .ok_or(SetupError::OpeningHandExceedsDeck)?;
                continue;
            }
            if options.opening_hands_kept {
                // A pre-dealt fixture hand does not change the format's
                // starting hand size for a later subgame.
                player.opening_hand.status = crate::state::OpeningHandStatus::Kept;
            } else {
                player.opening_hand.starting_size = u32::try_from(options.opening_size(player.id))
                    .map_err(|_| SetupError::OpeningHandExceedsDeck)?;
                if options.starting_player_chooser == Some(player.id) {
                    player.opening_hand.status =
                        crate::state::OpeningHandStatus::ChoosingStartingPlayer;
                }
            }
        }
        let characteristic_rules = super::command::characteristic_rules(&pack);
        let mut engine = Self {
            pack,
            characteristic_rules: Arc::new(characteristic_rules),
            initial_state: super::share_state(state.clone()),
            journal_base_state: None,
            state,
            idempotency: BTreeMap::new(),
            batches: Vec::new(),
            committed_hash: None,
            had_committed_batch: false,
            last_priority_grant_cause: super::PriorityGrantCause::TurnBoundary,
            in_flight: None,
            boundary_work: None,
            work_budget: super::DEFAULT_WORK_BUDGET,
            execution_mode: super::ExecutionMode::Checked,
            rules_text_cache: std::sync::Arc::new(std::sync::Mutex::new(
                vizier_content_magic::RulesTextCache::default(),
            )),
            assumed_unbounded_mana: std::collections::BTreeMap::new(),
            cost_query_regions: None,
            count_order: Vec::new(),
            resolution_progress: None,
        };
        for player in &topology.players {
            engine.add_deck(
                player.seat,
                player.player,
                decks.get(&player.player).expect("validated deck"),
                if options.starting_player_chooser.is_some() {
                    0
                } else {
                    options.opening_size(player.player)
                },
            )?;
        }
        for override_size in options.hand_sizes {
            if let Some(maximum) = override_size.maximum {
                super::hand_size::setup_maximum(&mut engine.state, override_size.player, maximum)
                    .map_err(SetupError::Arena)?;
            }
        }
        let flow = engine.active_flow_id();
        let revision = engine.state.revision;
        let starting_player = topology.active_player;
        let active_flow = engine
            .state
            .instances
            .get_mut(engine.state.active_game_id())
            .expect("root game")
            .flows
            .get_mut(flow)
            .expect("root flow");
        active_flow.turn.phase = crate::state::PhaseKind::PrecombatMain;
        active_flow.turn.step = None;
        active_flow.priority = crate::state::PriorityState::Window {
            holder: starting_player,
            started_with: starting_player,
            passed: Vec::new(),
            revision,
        };
        if !options.opening_hands_kept {
            active_flow.turn.phase = crate::state::PhaseKind::Beginning;
            active_flow.turn.step = Some(crate::state::StepKind::Untap);
            active_flow.priority = crate::state::PriorityState::Unavailable;
        }
        // A choice of who plays first records its own result.
        if options.starting_player_chooser.is_none() && engine.pack.tracks_player_acts() {
            super::starting_player::record_setup(&mut engine.state, starting_player);
        }
        engine.state.validate().map_err(SetupError::State)?;
        engine.initial_state = crate::game::share_state(engine.state.clone());
        Ok(engine)
    }

    /// Constructs a rules-started match whose players must keep their opening
    /// hands before the first main phase begins.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid players, decks, definitions, or setup
    /// values.
    ///
    /// # Panics
    ///
    /// Panics only if the validated configured constructor violates its root
    /// game or flow invariants.
    pub fn new_complete_match(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
        opening_hand: usize,
    ) -> Result<Self, SetupError> {
        let topology =
            TopologyDescriptor::standard_two_player([players[0].0, players[1].0], 20_i64.into());
        Self::new_topology_configured(
            match_id,
            rng_seed,
            pack,
            &topology,
            players.into_iter().collect(),
            SetupOptions {
                starting_player_chooser: None,
                semantic_opening: None,
                hand_sizes: &[],
                opening_hand,
                opening_hands_kept: false,
                unlimited_mana: false,
                format_hash: None,
            },
        )
    }

    /// Constructs a complete match after deterministically shuffling both
    /// libraries with the match RNG.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid setup data or an impossible RNG domain.
    pub fn new_shuffled_complete_match(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
        opening_hand: usize,
    ) -> Result<Self, SetupError> {
        Self::new_shuffled_match(
            match_id,
            rng_seed,
            pack,
            players,
            ShuffledSetupOptions {
                companions: None,
                opening_ante: None,
                opening_permanents: &[],
                opening_hand,
                starting_life: [20; 2],
                unlimited_mana: false,
                ante: false,
                format_hash: None,
            },
        )
    }

    /// Constructs a shuffled, rules-started two-player match with the format's
    /// starting life.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid setup data or an impossible RNG domain.
    pub fn new_shuffled_configured_match(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
        opening_hand: usize,
        starting_life: i64,
    ) -> Result<Self, SetupError> {
        Self::new_shuffled_match(
            match_id,
            rng_seed,
            pack,
            players,
            ShuffledSetupOptions {
                companions: None,
                opening_ante: None,
                opening_permanents: &[],
                opening_hand,
                starting_life: [starting_life; 2],
                unlimited_mana: false,
                ante: false,
                format_hash: None,
            },
        )
    }

    /// Constructs a shuffled match under an explicitly pinned format policy.
    ///
    /// The host validates the policy and supplies its canonical hash; rules
    /// execution stores that hash in the match header and every checkpoint.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid setup data or an impossible RNG domain.
    pub fn new_shuffled_pinned_match(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
        opening_hand: usize,
        starting_life: i64,
        format_hash: Hash256,
    ) -> Result<Self, SetupError> {
        let outside_game = [(players[0].0, Vec::new()), (players[1].0, Vec::new())];
        Self::new_shuffled_match_with_outside_game(
            match_id,
            rng_seed,
            pack,
            players,
            outside_game,
            ShuffledSetupOptions {
                companions: None,
                opening_ante: None,
                opening_permanents: &[],
                opening_hand,
                starting_life: [starting_life; 2],
                unlimited_mana: false,
                ante: false,
                format_hash: Some(format_hash),
            },
        )
    }

    /// Constructs a shuffled match under an explicitly pinned format policy,
    /// including each player's bounded outside-game card pool.
    ///
    /// Outside-game cards are represented as owned components without live
    /// game objects until an effect brings one into the game.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid setup data, unknown definitions, or an
    /// impossible RNG domain.
    pub fn new_shuffled_pinned_match_with_sideboards(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        decks: super::PinnedMatchDecks,
        opening_hand: usize,
        starting_life: i64,
        format_hash: Hash256,
    ) -> Result<Self, SetupError> {
        Self::new_shuffled_match_with_outside_game(
            match_id,
            rng_seed,
            pack,
            decks.main,
            decks.sideboards,
            ShuffledSetupOptions {
                companions: None,
                opening_ante: None,
                opening_permanents: &[],
                opening_hand,
                starting_life: [starting_life; 2],
                unlimited_mana: false,
                ante: false,
                format_hash: Some(format_hash),
            },
        )
    }

    /// Constructs a pinned match with independent starting life and explicit ante.
    ///
    /// # Errors
    ///
    /// Rejects invalid resources, decks, definitions, or impossible RNG domains.
    pub fn new_shuffled_pinned_scenario(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        decks: super::PinnedMatchDecks,
        scenario: &super::PinnedMatchScenario,
        format_hash: Hash256,
    ) -> Result<Self, SetupError> {
        if scenario.opening_permanents.len() > 16 {
            return Err(SetupError::InvalidOpeningPermanent);
        }
        Self::new_shuffled_match_with_outside_game(
            match_id,
            rng_seed,
            pack,
            decks.main,
            decks.sideboards,
            ShuffledSetupOptions {
                companions: None,
                opening_ante: scenario.opening_ante,
                opening_permanents: &scenario.opening_permanents,
                opening_hand: scenario.opening_hand,
                starting_life: scenario.starting_life,
                unlimited_mana: false,
                ante: scenario.ante,
                format_hash: Some(format_hash),
            },
        )
    }

    /// Constructs the cardpack playtest format with unlimited nonsnow mana for
    /// every player, then shuffles and deals the supplied decks. The format
    /// enables ante when any supplied definition requires it.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid setup data or an impossible RNG domain.
    pub fn new_shuffled_playtest_match(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
        opening_hand: usize,
    ) -> Result<Self, SetupError> {
        let ante = players.iter().any(|(_, deck)| {
            deck.iter()
                .any(|definition| pack.requires_ante(*definition) == Some(true))
        });
        Self::new_shuffled_match(
            match_id,
            rng_seed,
            pack,
            players,
            ShuffledSetupOptions {
                companions: None,
                opening_ante: None,
                opening_permanents: &[],
                opening_hand,
                starting_life: [20; 2],
                unlimited_mana: true,
                ante,
                format_hash: None,
            },
        )
    }

    /// Constructs the cardpack playtest format with unlimited nonsnow mana and
    /// a bounded outside-game pool for each player.
    ///
    /// This convenience constructor keeps focused rules tests independent of
    /// mana-base setup while exercising the same outside-game component model
    /// used by pinned service matches.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid setup data, unknown definitions, or an
    /// impossible RNG domain.
    pub fn new_shuffled_playtest_match_with_outside_game(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
        outside_game: [(PlayerId, Vec<DefinitionId>); 2],
        opening_hand: usize,
    ) -> Result<Self, SetupError> {
        let ante = players.iter().any(|(_, deck)| {
            deck.iter()
                .any(|definition| pack.requires_ante(*definition) == Some(true))
        });
        Self::new_shuffled_match_with_outside_game(
            match_id,
            rng_seed,
            pack,
            players,
            outside_game,
            ShuffledSetupOptions {
                companions: None,
                opening_ante: None,
                opening_permanents: &[],
                opening_hand,
                starting_life: [20; 2],
                unlimited_mana: true,
                ante,
                format_hash: None,
            },
        )
    }

    /// Constructs an ante match, shuffles both libraries, antes one random
    /// card per player, and then deals opening hands.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid setup data, undersized decks, or an
    /// impossible RNG domain.
    pub fn new_shuffled_ante_match(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
        opening_hand: usize,
    ) -> Result<Self, SetupError> {
        Self::new_shuffled_match(
            match_id,
            rng_seed,
            pack,
            players,
            ShuffledSetupOptions {
                companions: None,
                opening_ante: None,
                opening_permanents: &[],
                opening_hand,
                starting_life: [20; 2],
                unlimited_mana: false,
                ante: true,
                format_hash: None,
            },
        )
    }

    fn new_shuffled_match(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
        options: ShuffledSetupOptions,
    ) -> Result<Self, SetupError> {
        let outside_game = [(players[0].0, Vec::new()), (players[1].0, Vec::new())];
        Self::new_shuffled_match_with_outside_game(
            match_id,
            rng_seed,
            pack,
            players,
            outside_game,
            options,
        )
    }

    fn new_shuffled_match_with_outside_game(
        match_id: MatchId,
        rng_seed: [u8; 32],
        pack: CardPack,
        players: [(PlayerId, Vec<DefinitionId>); 2],
        outside_game: [(PlayerId, Vec<DefinitionId>); 2],
        options: ShuffledSetupOptions,
    ) -> Result<Self, SetupError> {
        let minimum = options
            .opening_hand
            .checked_add(usize::from(options.ante))
            .ok_or(SetupError::OpeningHandExceedsDeck)?;
        if players.iter().any(|(_, deck)| deck.len() < minimum) {
            return Err(SetupError::OpeningHandExceedsDeck);
        }
        let mut topology = TopologyDescriptor::standard_two_player(
            [players[0].0, players[1].0],
            options.starting_life[0].into(),
        );
        for (player, life) in topology.players.iter_mut().zip(options.starting_life) {
            if life <= 0 {
                return Err(SetupError::StartingLifeNotPositive);
            }
            player.starting_life = life.into();
        }
        if options.ante {
            topology.enabled_shared_zones.insert(ZoneKind::Ante);
        }
        let mut engine = Self::new_topology_configured(
            match_id,
            rng_seed,
            pack,
            &topology,
            players.into_iter().collect(),
            SetupOptions {
                starting_player_chooser: None,
                semantic_opening: None,
                hand_sizes: &[],
                opening_hand: 0,
                opening_hands_kept: false,
                unlimited_mana: options.unlimited_mana,
                format_hash: options.format_hash,
            },
        )?;
        for (player, definitions) in outside_game {
            engine.add_outside_game_cards(player, &definitions)?;
        }
        for (slot, permanent) in options.opening_permanents.iter().copied().enumerate() {
            engine.add_opening_permanent(slot, permanent)?;
        }
        for player in engine
            .state
            .instances
            .get_mut(engine.state.active_game_id())
            .expect("root")
            .players
            .values_mut()
        {
            player.opening_hand.starting_size = u32::try_from(options.opening_hand)
                .map_err(|_| SetupError::OpeningHandExceedsDeck)?;
        }
        if let Some(companions) = options.companions {
            super::companion::install(&mut engine, companions)?;
        }
        engine.state.validate().map_err(SetupError::State)?;
        engine.initial_state = crate::game::share_state(engine.state.clone());
        engine.commit_setup_shuffles(&topology, options.opening_hand, options.opening_ante)?;
        Ok(engine)
    }

    pub(super) fn add_outside_game_cards(
        &mut self,
        player: PlayerId,
        definitions: &[DefinitionId],
    ) -> Result<(), SetupError> {
        self.committed_hash = None;
        if !self.active_game().players.contains_key(&player) {
            return Err(SetupError::PlayersNotDistinct);
        }
        let mut components = Vec::with_capacity(definitions.len());
        for definition in definitions.iter().copied() {
            if self.pack.physical_card(definition).is_none() {
                return Err(SetupError::UnknownDefinition);
            }
            let component = Arc::make_mut(&mut self.state.components)
                .insert_with(|id| CardComponentState {
                    id,
                    owner: ComponentOwner::Player(player),
                    definition,
                    origin: ComponentOrigin::OutsideGame,
                    current_object: None,
                    designations: Vec::new(),
                })
                .map_err(SetupError::Arena)?;
            components.push(component);
        }
        self.state
            .instances
            .get_mut(self.state.active_game_id())
            .expect("root game")
            .players
            .get_mut(&player)
            .expect("validated outside-game player")
            .outside_game
            .extend(components);
        Ok(())
    }

    fn commit_setup_shuffles(
        &mut self,
        topology: &TopologyDescriptor,
        opening_hand: usize,
        opening_ante: Option<(PlayerId, u32)>,
    ) -> Result<(), SetupError> {
        let selected = opening_ante.map(|(player, slot)| {
            if !topology.enabled_shared_zones.contains(&ZoneKind::Ante) {
                return Err(SetupError::InvalidAnteSelection);
            }
            self.state.components.iter().find_map(|(_, component)| {
                (component.owner == ComponentOwner::Player(player)
                    && matches!(component.origin, ComponentOrigin::Deck { slot: s, .. } if s == slot))
                    .then_some(component.current_object).flatten().map(|object| (player, object))
            }).ok_or(SetupError::InvalidAnteSelection)
        }).transpose()?;
        let players = topology
            .players
            .iter()
            .map(|player| player.player)
            .collect::<Vec<_>>();
        let mutations = super::opening_hands::prepare(
            self,
            &players,
            opening_hand,
            topology.enabled_shared_zones.contains(&ZoneKind::Ante),
            selected,
        )
        .map_err(SetupError::ShuffleFaulted)?;
        let active = topology.active_player;
        let meta = super::MagicCommandMeta {
            match_id: self.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: active,
            base_revision: self.state.revision,
            origin: super::CommandOrigin::System,
        };
        let mut outcome = self.commit(meta, RulesSource::Rule(RuleTag(103)), mutations);
        while matches!(outcome, super::MagicOutcome::WorkYield(_)) {
            outcome = self
                .resume_work_untracked()
                .expect("setup yield retains boundary work")
                .1;
        }
        match outcome {
            super::MagicOutcome::Committed(_) => Ok(()),
            super::MagicOutcome::Rejected(error) => Err(SetupError::ShuffleRejected(error)),
            super::MagicOutcome::Faulted(error) => Err(SetupError::ShuffleFaulted(error)),
            super::MagicOutcome::SuspendedVariables(_)
            | super::MagicOutcome::SuspendedModes(_)
            | super::MagicOutcome::Suspended(_)
            | super::MagicOutcome::SuspendedObjectChoice(_)
            | super::MagicOutcome::SuspendedTapState(_)
            | super::MagicOutcome::SuspendedBasicLandType(_)
            | super::MagicOutcome::SuspendedTextWord(_)
            | super::MagicOutcome::SuspendedManaAbility(_)
            | super::MagicOutcome::SuspendedDamageOrder(_)
            | super::MagicOutcome::SuspendedReplacement(_)
            | super::MagicOutcome::SuspendedObjectGroup(_)
            | super::MagicOutcome::SuspendedProliferate(_)
            | super::MagicOutcome::SuspendedVenture(_)
            | super::MagicOutcome::SuspendedComponent(_)
            | super::MagicOutcome::SuspendedDiscardPlacement(_)
            | super::MagicOutcome::SuspendedPayment(_)
            | super::MagicOutcome::WorkYield(_)
            | super::MagicOutcome::SuspendedValueChoice(_)
            | super::MagicOutcome::DecisionAborted => Err(SetupError::UnexpectedShuffleOutcome),
        }
    }

    fn add_deck(
        &mut self,
        seat: SeatId,
        player: PlayerId,
        deck: &[DefinitionId],
        opening_hand: usize,
    ) -> Result<(), SetupError> {
        let library = self.location(ZoneKind::Library, Some(player));
        let hand = self.location(ZoneKind::Hand, Some(player));
        let split = deck.len() - opening_hand;
        for (slot, definition) in deck[..split].iter().copied().enumerate() {
            self.add_setup_card(
                player,
                definition,
                library,
                ComponentOrigin::Deck {
                    seat,
                    slot: u32::try_from(slot).expect("validated deck slot"),
                },
                ObjectRole::ZoneCard,
            )?;
        }
        for (offset, definition) in deck[split..].iter().copied().enumerate().rev() {
            self.add_setup_card(
                player,
                definition,
                hand,
                ComponentOrigin::Deck {
                    seat,
                    slot: u32::try_from(split + offset).expect("validated deck slot"),
                },
                ObjectRole::ZoneCard,
            )?;
        }
        Ok(())
    }

    fn add_opening_permanent(
        &mut self,
        slot: usize,
        permanent: super::PinnedOpeningPermanent,
    ) -> Result<(), SetupError> {
        if !self.active_game().players.contains_key(&permanent.player) {
            return Err(SetupError::InvalidOpeningPermanent);
        }
        let card = self
            .pack
            .get(permanent.definition)
            .ok_or(SetupError::UnknownDefinition)?;
        if card.layout != Layout::Normal || card.faces.len() != 1 {
            return Err(SetupError::InvalidOpeningPermanent);
        }
        let face = self
            .pack
            .catalog()
            .face(card.default_face)
            .ok_or(SetupError::UnknownDefinition)?;
        let types = &self.pack.catalog().registries.card_types;
        if !PermanentType::ALL
            .iter()
            .filter_map(|kind| types.id_for(kind.oracle_name()))
            .any(|kind| face.type_line.card_types.contains(&kind))
            || self
                .pack
                .catalog()
                .registries
                .subtypes
                .id_for("Aura")
                .is_some_and(|aura| face.type_line.subtypes.contains(&aura))
        {
            return Err(SetupError::InvalidOpeningPermanent);
        }
        let timestamp = Timestamp(0);
        let battlefield = self.location(ZoneKind::Battlefield, None);
        self.add_setup_card(
            permanent.player,
            permanent.definition,
            battlefield,
            ComponentOrigin::Scenario {
                slot: u32::try_from(slot).expect("bounded setup slot"),
            },
            ObjectRole::Permanent(PermanentState {
                base_controller: permanent.player,
                controlled_since: timestamp,
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: GameInt::ZERO,
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
        )
    }

    /// Installs a variant fixture's emblems before gameplay begins.
    ///
    /// # Errors
    /// Rejects games already in progress, unknown owners, and missing emblem templates.
    ///
    /// # Panics
    /// Panics if the active game or its command region is missing from a
    /// previously validated fixture.
    pub fn with_fixture_emblems(
        self,
        emblems: &[(PlayerId, crate::state::emblem::FixtureEmblem)],
    ) -> Result<Self, SetupError> {
        let definitions = emblems
            .iter()
            .map(|(owner, emblem)| {
                let definition = emblem
                    .template(self.card_pack())
                    .ok_or(SetupError::InvalidOpeningEmblem)?;
                Ok((*owner, definition))
            })
            .collect::<Result<Vec<_>, SetupError>>()?;
        self.with_initial_emblems(&definitions)
    }

    pub(in crate::game) fn with_initial_emblems(
        mut self,
        emblems: &[(PlayerId, DefinitionId)],
    ) -> Result<Self, SetupError> {
        if self.had_committed_batch
            || self.in_flight.is_some()
            || self.boundary_work.is_some()
            || emblems.iter().any(|(owner, emblem)| {
                !self.active_game().players.contains_key(owner)
                    || crate::state::emblem::ability_face(self.pack.catalog(), *emblem).is_none()
            })
        {
            return Err(SetupError::InvalidOpeningEmblem);
        }
        let game = self.state.active_game_id();
        let location = self
            .state
            .active_flow_context()
            .ok()
            .and_then(|context| context.location(ZoneKind::Command, None))
            .ok_or(SetupError::InvalidOpeningEmblem)?;
        for &(owner, emblem) in emblems {
            let object = self
                .state
                .objects_mut()
                .insert_with(|id| ObjectState {
                    id,
                    game,
                    location,
                    representation: Representation::Emblem {
                        definition: emblem,
                        owner,
                        source: None,
                    },
                    role: ObjectRole::Emblem { controller: owner },
                    keyword_counter_stamps: None,
                    counters: BTreeMap::new(),
                    designations: crate::state::SharedDesignationSet::new(),
                    provenance: ObjectProvenance::created(id, EventSeq(0)),
                    created_at: Timestamp(0),
                    entered_location_at: Timestamp(0),
                })
                .map_err(SetupError::Arena)?;
            self.state
                .instances
                .get_mut(game)
                .expect("root game")
                .regions
                .get_mut(location.region)
                .expect("command region")
                .loose_objects
                .push(object);
        }
        self.state.validate().map_err(SetupError::State)?;
        self.initial_state = super::share_state(self.state.clone());
        Ok(self)
    }

    /// Give each owner the empty deck of the command zone that a recipient
    /// root needs before it places the deck cards (rules 314.2 and 904.4).
    pub(in crate::game) fn with_initial_variant_decks(
        mut self,
        owners: &[PlayerId],
    ) -> Result<Self, SetupError> {
        if owners.is_empty() {
            return Ok(self);
        }
        let game = self.state.active_game_id();
        let instance = self.state.instances.get_mut(game).expect("root game");
        for &owner in owners {
            instance
                .add_variant_deck(owner)
                .map_err(SetupError::Arena)?;
        }
        self.state.validate().map_err(SetupError::State)?;
        self.initial_state = super::share_state(self.state.clone());
        Ok(self)
    }

    fn add_setup_card(
        &mut self,
        player: PlayerId,
        definition: DefinitionId,
        location: crate::state::ObjectLocation,
        origin: ComponentOrigin,
        role: ObjectRole,
    ) -> Result<(), SetupError> {
        let face = self
            .pack
            .physical_card(definition)
            .ok_or(SetupError::UnknownDefinition)?
            .default_face;
        let component = Arc::make_mut(&mut self.state.components)
            .insert_with(|id| CardComponentState {
                id,
                owner: ComponentOwner::Player(player),
                definition,
                origin,
                current_object: None,
                designations: Vec::new(),
            })
            .map_err(SetupError::Arena)?;
        let game = self.state.active_game_id();
        let object = self
            .state
            .objects_mut()
            .insert_with(|id| ObjectState {
                id,
                game,
                location,
                representation: Representation::CardLike(CardLikeRepresentation {
                    substrate: CardSubstrate::Components {
                        definition,
                        components: Arc::new(vec![component]),
                        arrangement: ComponentArrangement::Single { component },
                    },
                    face: FaceState {
                        face,
                        face_down: None,
                        orientation: FaceOrientation::Normal,
                        cast_method: None,
                        mask_payment: None,
                    },
                    copy: None,
                }),
                role,
                keyword_counter_stamps: None,
                counters: BTreeMap::new(),
                designations: crate::state::SharedDesignationSet::new(),
                provenance: ObjectProvenance::created(id, EventSeq(0)),
                created_at: Timestamp(0),
                entered_location_at: Timestamp(0),
            })
            .map_err(SetupError::Arena)?;
        Arc::make_mut(&mut self.state.components)
            .get_mut(component)
            .expect("component")
            .current_object = Some(object);
        self.state
            .instances
            .get_mut(game)
            .expect("root game")
            .regions
            .get_mut(location.region)
            .expect("setup region")
            .loose_objects
            .push(object);
        Ok(())
    }
}

fn validate_decks(
    pack: &CardPack,
    topology: &TopologyDescriptor,
    decks: Vec<(PlayerId, Vec<DefinitionId>)>,
    options: SetupOptions<'_>,
) -> Result<BTreeMap<PlayerId, Vec<DefinitionId>>, SetupError> {
    let mut by_player = BTreeMap::new();
    let ante = topology.enabled_shared_zones.contains(&ZoneKind::Ante);
    for (player, deck) in decks {
        if deck.len() < options.opening_size(player) {
            return Err(SetupError::OpeningHandExceedsDeck);
        }
        for definition in &deck {
            match pack.requires_ante(*definition) {
                None => return Err(SetupError::UnknownDefinition),
                Some(true) if options.semantic_opening.is_none() && !ante => {
                    return Err(SetupError::AnteRequired);
                }
                Some(_) => {}
            }
        }
        if by_player.insert(player, deck).is_some() {
            return Err(SetupError::DuplicatePlayerDeck);
        }
    }
    if by_player.len() != topology.players.len()
        || topology
            .players
            .iter()
            .any(|player| !by_player.contains_key(&player.player))
    {
        return Err(SetupError::DeckTopologyMismatch);
    }
    Ok(by_player)
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
