//! Private authoring before the opening deal. No executable root is returned
//! until the caller explicitly chooses how play should start.
use super::{
    EditorTurnBoundary, EditorTurnHistory, MagicEngine, PositionDraft, PositionEdit,
    PositionEditError, SemanticSetup, rebase, turn,
};
use crate::state::{
    MagicEventKind, OpeningHandState, OpeningHandStatus, TopologyDescriptor, TurnPlayer,
    ZoneChangeContext, ZoneKind,
};
use crate::{CardPack, PinnedMatchDecks};
use vizier_core::{MatchId, PlayerId};

/// Starting an authored position and dealing a new game are distinct choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorSetupStart {
    /// Deal seven cards per seat, then offer the normal mulligan decisions.
    /// With `shuffle: false`, preserve the library order selected by the editor.
    OpeningHands { player: PlayerId, shuffle: bool },
    /// Keep exactly the authored hands and start at the selected first-turn
    /// priority boundary, without inventing skipped draws or turn actions.
    Position {
        player: PlayerId,
        boundary: EditorTurnBoundary,
    },
}

/// A setup is not a running game, a mulligan decision, or a kept empty hand.
/// Its engine is private inspection data; it must never be connected to players
/// or bots. Store the construction input and typed edits until finalization.
#[derive(Clone)]
pub struct PositionSetup {
    draft: PositionDraft,
}

impl PositionSetup {
    /// Create an undealt setup from bottom-to-top libraries and sideboards.
    /// Empty libraries are valid while authoring. No shuffle, deal, keep,
    /// state-based action or turn-based action occurs here.
    ///
    /// # Errors
    /// Refuses zero identity, more than 4096 total cards, or invalid decks.
    pub fn new(
        match_id: MatchId,
        seed: [u8; 32],
        pack: CardPack,
        decks: PinnedMatchDecks,
    ) -> Result<Self, PositionEditError> {
        let count = decks
            .main
            .iter()
            .chain(&decks.sideboards)
            .try_fold(0_usize, |sum, (_, cards)| sum.checked_add(cards.len()));
        if match_id == MatchId([0; 16]) || count.is_none_or(|count| count > 4096) {
            return Err(PositionEditError::Bounds);
        }
        let players = [decks.main[0].0, decks.main[1].0];
        if players[0] == players[1]
            || decks.sideboards[0].0 == decks.sideboards[1].0
            || decks
                .sideboards
                .iter()
                .any(|(player, _)| !players.contains(player))
        {
            return Err(PositionEditError::MissingPlayer);
        }
        let topology = TopologyDescriptor::standard_two_player(players, 20.into());
        let opening = players.map(|player| (player, OpeningHandState::new(7, 0)));
        let engine = MagicEngine::new_with_semantic_opening_and_outside_game(
            match_id,
            seed,
            pack,
            &topology,
            decks.main.into_iter().collect(),
            decks.sideboards.into_iter().collect(),
            &opening,
        )
        .map_err(|_| PositionEditError::InvalidPosition)?;
        Ok(Self {
            draft: PositionDraft {
                engine,
                source_match: match_id,
                revision: 0,
            },
        })
    }

    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.draft.revision()
    }

    /// Full private inspection state. This is not a playable engine boundary.
    #[must_use]
    pub fn engine(&self) -> &MagicEngine {
        self.draft.engine()
    }

    /// Apply an atomic setup batch. Turn selection belongs to the explicit
    /// continuation, so it cannot silently replace the pending opening deal.
    ///
    /// # Errors
    /// Refuses stale revisions, turn edits, recorded actions and invalid physical edits.
    pub fn apply(
        &mut self,
        revision: u64,
        edits: &[PositionEdit],
    ) -> Result<(), PositionEditError> {
        if revision != self.revision() {
            return Err(PositionEditError::StaleRevision);
        }
        if edits.iter().any(|edit| {
            matches!(
                edit,
                PositionEdit::Turn { .. } | PositionEdit::PlayAction(_)
            )
        }) {
            return Err(PositionEditError::SetupContinuationRequired);
        }
        self.draft.apply(revision, edits)
    }

    /// Preview precisely the chosen start without consuming the setup or RNG.
    ///
    /// # Errors
    /// Refuses stale revisions, unsupported players and incomplete opening hands.
    pub fn validate(
        &self,
        revision: u64,
        start: EditorSetupStart,
    ) -> Result<MagicEngine, PositionEditError> {
        if revision != self.revision() {
            return Err(PositionEditError::StaleRevision);
        }
        finish(self.draft.engine.clone(), start)
    }

    /// Construct an independently identified executable game from this setup.
    ///
    /// # Errors
    /// Refuses stale revisions, reused/zero identity or invalid continuation.
    pub fn fork(
        &self,
        revision: u64,
        match_id: MatchId,
        start: EditorSetupStart,
    ) -> Result<MagicEngine, PositionEditError> {
        if revision != self.revision() {
            return Err(PositionEditError::StaleRevision);
        }
        if match_id == self.draft.source_match || match_id == MatchId([0; 16]) {
            return Err(PositionEditError::InvalidFork);
        }
        let mut engine = self.draft.engine.clone();
        engine.state.header.match_id = match_id;
        engine.state.rng = engine.state.rng.for_match_fork(match_id);
        rebase(&mut engine);
        finish(engine, start)
    }
}

fn finish(engine: MagicEngine, start: EditorSetupStart) -> Result<MagicEngine, PositionEditError> {
    let player = match start {
        EditorSetupStart::OpeningHands { player, .. }
        | EditorSetupStart::Position { player, .. } => player,
    };
    let mut setup = SemanticSetup::new(engine).map_err(|_| PositionEditError::InvalidPosition)?;
    first_player(&mut setup, player)?;
    match start {
        EditorSetupStart::OpeningHands { shuffle, .. } => deal(&mut setup, shuffle)?,
        EditorSetupStart::Position { boundary, .. } => {
            let engine = setup.engine();
            let events = engine
                .active_game()
                .players
                .values()
                .map(|seat| MagicEventKind::OpeningHandChanged {
                    game: engine.state.active_game_id(),
                    player: seat.id,
                    before: seat.opening_hand,
                    after: OpeningHandState {
                        status: OpeningHandStatus::Kept,
                        ..seat.opening_hand
                    },
                })
                .collect();
            setup
                .stage(events)
                .map_err(|_| PositionEditError::InvalidPosition)?;
            turn::apply(
                &mut setup,
                player,
                boundary,
                EditorTurnHistory::RetainCurrent,
            )?;
        }
    }
    setup
        .finish()
        .map_err(|_| PositionEditError::InvalidPosition)
}

fn first_player(setup: &mut SemanticSetup, player: PlayerId) -> Result<(), PositionEditError> {
    let engine = setup.engine();
    if engine.player(player).is_none() {
        return Err(PositionEditError::MissingPlayer);
    }
    let before = engine.active_flow().turn.clone();
    let mut after = before.clone();
    after.player = TurnPlayer::Active(player);
    after.normal_turn_player = player;
    after.player_turn_starts =
        std::collections::BTreeMap::from([(player, after.started_at)]).into();
    setup
        .stage(vec![MagicEventKind::TurnChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before,
            after,
        }])
        .map_err(|_| PositionEditError::InvalidPosition)
}

fn deal(setup: &mut SemanticSetup, shuffle: bool) -> Result<(), PositionEditError> {
    let engine = setup.engine();
    let players = engine
        .active_game()
        .players
        .keys()
        .copied()
        .collect::<Vec<_>>();
    for player in &players {
        if !engine
            .objects_in(engine.location(ZoneKind::Hand, Some(*player)))
            .is_empty()
        {
            return Err(PositionEditError::SetupHandNotEmpty);
        }
        if engine
            .objects_in(engine.location(ZoneKind::Library, Some(*player)))
            .len()
            < 7
        {
            return Err(PositionEditError::SetupShortLibrary);
        }
    }
    let events = if shuffle {
        crate::game::opening_hands::prepare(engine, &players, 7, false, None)
            .map_err(|_| PositionEditError::InvalidPosition)?
    } else {
        let context = ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        };
        let hands = players
            .iter()
            .map(|player| (*player, 7))
            .collect::<Vec<_>>();
        let (event, failures) =
            crate::game::opening_hands::deal_events(&engine.state, &context, &hands)
                .map_err(|_| PositionEditError::InvalidPosition)?;
        debug_assert!(failures.is_empty());
        event.into_iter().collect()
    };
    setup
        .stage(events)
        .map_err(|_| PositionEditError::InvalidPosition)
}
