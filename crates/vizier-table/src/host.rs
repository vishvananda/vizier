#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! A `magic-table/v1` host engine: games in memory over one card pack.
//!
//! The host deals the decks, owns the engines and submits the commands.
//! [`TableSession`] does everything else.

use std::collections::{BTreeMap, BTreeSet};

use magic_table_proto::messages::{CardSupportStatus, CardValidationEntry};
use magic_table_proto::{
    CardRef, CombatDamageMode, DecisionAnswer, DeckDisclosure, DeckSpec, HostCapabilities,
    HostToRunnerMessage, InteractionId, ManaMode, PROTOCOL_MINOR, PROTOCOL_VERSION,
    RejectionReasonCode, RunnerToHostMessage, SeatId,
};
use vizier_core::{CardDefId, CheckedI64, MatchId, PlayerId};
use vizier_magic::state::{
    PlayerTopology, SeatId as VSeatId, TopologyDescriptor, ZoneKind as VZone,
};
use vizier_magic::{CardPack, ExecutionMode, MagicEngine};

use crate::cards::VizierCardIndex;
use crate::handles::{MAX_SEATS, seat_to_player, splitmix64};
use crate::session::{TableCommand, TableError, TableOptions, TableRejection, TableSession};

/// Advances the splitmix64 stream at `state` and returns its next value.
/// How many batches of its journal a game keeps at least.
const KEPT_BATCHES: usize = 32;

const fn next_random(state: &mut u64) -> u64 {
    let value = splitmix64(*state);
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value
}

fn shuffle<T>(items: &mut [T], mut seed: u64) {
    for last in (1..items.len()).rev() {
        let bound = last as u64 + 1;
        let other = usize::try_from(next_random(&mut seed) % bound).unwrap_or(0);
        items.swap(last, other);
    }
}

/// A `magic-table/v1` host engine backed by Vizier.
pub struct VizierTableHost {
    pack: CardPack,
    card_index: VizierCardIndex,
    catalog_digest: String,
    games: BTreeMap<String, Game>,
}

struct Game {
    engine: MagicEngine,
    session: TableSession,
}

impl VizierTableHost {
    /// A host for decks of the cards in `pack`.
    #[must_use]
    pub fn with_pack(pack: CardPack) -> Self {
        Self {
            card_index: VizierCardIndex::from_pack(&pack),
            catalog_digest: format!("sha256:vizier-pack-{:?}", pack.canonical_hash()),
            pack,
            games: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn capabilities(&self) -> HostCapabilities {
        HostCapabilities {
            engine_name: "vizier".to_owned(),
            engine_version: env!("CARGO_PKG_VERSION").to_owned(),
            rules_edition: "2026-04-cr".to_owned(),
            card_catalog_digest: self.catalog_digest.clone(),
            min_seats: 2,
            max_seats: 8,
            supported_formats: [
                "freeform",
                "standard",
                "modern",
                "legacy",
                "vintage",
                "pauper",
                "commander",
            ]
            .map(str::to_owned)
            .to_vec(),
            deck_disclosures: vec![DeckDisclosure::Open, DeckDisclosure::Closed],
            mana_modes: vec![ManaMode::EngineAutopay, ManaMode::InteractiveTap],
            combat_damage_modes: vec![
                CombatDamageMode::Manual,
                CombatDamageMode::AutoDefaultLethal,
            ],
            supports_modifier_facts: false,
            supports_loop_shortcuts: false,
            legacy_blocker_order: false,
        }
    }

    /// Answers one message of the runner.
    pub fn handle(&mut self, message: RunnerToHostMessage) -> HostToRunnerMessage {
        match message {
            RunnerToHostMessage::Hello { .. } => HostToRunnerMessage::HelloHostAck {
                protocol: PROTOCOL_VERSION.to_owned(),
                minor: PROTOCOL_MINOR,
                capabilities: self.capabilities(),
            },
            RunnerToHostMessage::ValidateDeck {
                request_id,
                format: _,
                deck,
            } => self.validate_deck(request_id, &deck),
            RunnerToHostMessage::NewGame {
                game_id,
                format: _,
                host_seed,
                decks,
                starting_life,
                mana_mode: _,
                combat_damage_mode: _,
                emit_public_view,
            } => {
                let options = TableOptions {
                    public_view: emit_public_view,
                };
                self.new_game(&game_id, host_seed, &decks, starting_life, options)
                    .unwrap_or_else(|detail| {
                        let code = RejectionReasonCode::ConstraintUnsatisfied;
                        refuse(game_id, "init", code, detail)
                    })
            }
            RunnerToHostMessage::Step {
                game_id,
                actor_seat,
                answer,
            } => self.with_game(game_id, |game| game.answer(actor_seat, &answer)),
            RunnerToHostMessage::ForceForfeit {
                game_id,
                seat,
                cause: _,
            } => self.with_game(game_id, |game| game.leave(seat)),
            RunnerToHostMessage::CloseGame { game_id } => {
                self.games.remove(&game_id);
                HostToRunnerMessage::GameClosed { game_id }
            }
        }
    }

    fn with_game(
        &mut self,
        game_id: String,
        act: impl FnOnce(&mut Game) -> HostToRunnerMessage,
    ) -> HostToRunnerMessage {
        if let Some(game) = self.games.get_mut(&game_id) {
            return act(game);
        }
        let detail = format!("unknown game_id '{game_id}'");
        let code = RejectionReasonCode::StaleInteractionId;
        refuse(game_id, "missing", code, detail)
    }

    fn resolve(&self, card: &CardRef) -> Option<CardDefId> {
        self.card_index.resolve(&self.pack, card)
    }

    fn validate_deck(&self, request_id: String, deck: &DeckSpec) -> HostToRunnerMessage {
        let listed = deck.main.iter().chain(&deck.sideboard);
        let card_statuses: Vec<_> = listed
            .map(|entry| &entry.card)
            .chain(&deck.commanders)
            .chain(&deck.companion)
            .map(|card| CardValidationEntry {
                card: card.clone(),
                support: match self.resolve(card) {
                    Some(_) => CardSupportStatus::Ok,
                    None => CardSupportStatus::UnknownCard,
                },
            })
            .collect();
        HostToRunnerMessage::ValidateDeckResult {
            request_id,
            valid: card_statuses
                .iter()
                .all(|entry| entry.support == CardSupportStatus::Ok),
            card_statuses,
        }
    }

    fn new_game(
        &mut self,
        game_id: &str,
        host_seed: u64,
        decks: &[DeckSpec],
        starting_life: i32,
        options: TableOptions,
    ) -> Result<HostToRunnerMessage, String> {
        if !(2..=MAX_SEATS).contains(&decks.len()) {
            return Err(format!("vizier supports 2..=8 seats, got {}", decks.len()));
        }
        let engine = self.deal(host_seed, decks, starting_life)?;
        let session =
            TableSession::new(game_id, &engine, options).map_err(|error| error.to_string())?;
        let mut game = Game { engine, session };
        let first = game.observe();
        self.games.insert(game_id.to_owned(), game);
        Ok(first)
    }

    /// Shuffles the decks and starts their engine, all from `host_seed`.
    fn deal(
        &self,
        host_seed: u64,
        decks: &[DeckSpec],
        starting_life: i32,
    ) -> Result<MagicEngine, String> {
        let mut players = Vec::with_capacity(decks.len());
        let mut libraries = Vec::with_capacity(decks.len());
        for (seat, deck) in (0..).map(SeatId).zip(decks) {
            let mut library = Vec::new();
            for entry in &deck.main {
                let card = self
                    .resolve(&entry.card)
                    .ok_or_else(|| format!("unknown card '{}'", entry.card.full_name))?;
                library.extend((0..entry.count).map(|_| card));
            }
            let player = seat_to_player(seat);
            let seed = u64::from(player.0).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            shuffle(&mut library, host_seed ^ seed);
            players.push(PlayerTopology {
                seat: VSeatId(u32::from(seat.0)),
                player,
                starting_life: CheckedI64::from(i64::from(starting_life)),
            });
            libraries.push((player, library));
        }
        let topology = TopologyDescriptor {
            players,
            teams: Vec::new(),
            active_player: PlayerId(1),
            enabled_shared_zones: BTreeSet::from([
                VZone::Battlefield,
                VZone::Exile,
                VZone::Command,
            ]),
        };
        let mut seed = [0_u8; 32];
        let mut stream = host_seed;
        for chunk in seed.as_chunks_mut::<8>().0 {
            *chunk = next_random(&mut stream).to_le_bytes();
        }
        let mut match_id = [0_u8; 16];
        match_id[..8].copy_from_slice(&host_seed.to_le_bytes());
        match_id[8..].copy_from_slice(&(decks.len() as u64).to_le_bytes());
        let mut engine = MagicEngine::new_complete_with_topology(
            MatchId(match_id),
            seed,
            self.pack.clone(),
            &topology,
            libraries,
            7,
        )
        .map_err(|error| format!("vizier setup failed: {error:?}"))?;
        engine.set_execution_mode(ExecutionMode::Production);
        Ok(engine)
    }
}

impl Game {
    fn observe(&mut self) -> HostToRunnerMessage {
        let step = self.session.observe(&self.engine);
        self.forget_journal();
        self.report(step)
    }

    fn answer(&mut self, seat: SeatId, answer: &DecisionAnswer) -> HostToRunnerMessage {
        let refusal = match self.session.decode(&self.engine, seat, answer) {
            // The other seats win even when the engine cannot take it.
            Ok(_) if matches!(answer, DecisionAnswer::Concede) => return self.leave(seat),
            Ok(command) => self.submit(command),
            Err(refusal) => Some(refusal),
        };
        match refusal {
            Some(refusal) => refusal.into_message(self.session.game_id().to_owned()),
            None => self.observe(),
        }
    }

    /// Takes a seat out of the game. A table of two ends here in any case.
    fn leave(&mut self, seat: SeatId) -> HostToRunnerMessage {
        let refused = match self.session.concede(&self.engine, seat) {
            Ok(command) => self.submit(command).is_some(),
            // The game is over: show its end again.
            Err(_) => false,
        };
        let step = if refused {
            match self.session.forfeit(&self.engine, seat) {
                // Another player's choice holds the concession up. The seat
                // stays until the runner asks again.
                Err(TableError::GameGoesOn(_)) => self.session.observe(&self.engine),
                step => step,
            }
        } else {
            self.session.observe(&self.engine)
        };
        self.report(step)
    }

    fn submit(&mut self, command: TableCommand) -> Option<TableRejection> {
        let outcome = self.engine.submit(command.meta, command.command);
        self.session.refusal(&outcome)
    }

    /// Drops the early journal of a long game, in portions. What the session
    /// still has to show stays. The journal also stays when the engine cannot
    /// cut it, which costs only memory.
    fn forget_journal(&mut self) {
        let batches = self.engine.batches();
        if batches.len() < 2 * KEPT_BATCHES {
            return;
        }
        let unshown = self.session.first_unshown_event().unwrap_or(0);
        let first_kept = batches[..=batches.len() - KEPT_BATCHES]
            .iter()
            .rfind(|batch| batch.first_event.0 <= unshown)
            .map(|batch| batch.base_revision);
        if let Some(revision) = first_kept {
            let _whole = self.engine.forget_journal_before(revision);
        }
    }

    fn report(&self, step: Result<crate::session::TableStep, TableError>) -> HostToRunnerMessage {
        let game_id = self.session.game_id().to_owned();
        match step {
            Ok(step) => step.into_message(game_id),
            Err(error) => refuse(
                game_id,
                "none",
                RejectionReasonCode::ConstraintUnsatisfied,
                error.to_string(),
            ),
        }
    }
}

fn refuse(
    game_id: String,
    interaction_id: &str,
    reason_code: RejectionReasonCode,
    detail: String,
) -> HostToRunnerMessage {
    HostToRunnerMessage::StepRejected {
        game_id,
        decision_seq: 0,
        interaction_id: InteractionId(interaction_id.to_owned()),
        reason_code,
        detail,
    }
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
