#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! `magic-table/v1` Host Engine adapter wrapping Vizier (`vizier_magic::MagicEngine`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use magic_table_catalog::CardCatalog;
use magic_table_proto::messages::{CardSupportStatus, CardValidationEntry, ViewerProjectionBundle};
use magic_table_proto::{
    AnswerSpec, CastMethodTag, CombatDamageMode, DecisionAnswer, DeckDisclosure, DeckSpec,
    HostCapabilities, HostToRunnerMessage, InFlightAnnouncement, InteractionId, ManaMode,
    PROTOCOL_MINOR, PROTOCOL_VERSION, RejectionReasonCode, RunnerToHostMessage, SeatId,
    TerminalReason,
};
use magic_table_transport::{SyncTransport, TransportError};
use vizier_core::{ActorId, CheckedI64, ClientCommandId, MatchId, PlayerId};
use vizier_magic::state::{
    PlayerTopology, SeatId as VSeatId, TopologyDescriptor, ZoneKind as VZone,
};
use vizier_magic::{
    BlockAssignment, CardPack, CommandOrigin, ExecutionMode, MagicCommand, MagicCommandMeta,
    MagicEngine, MagicOutcome, ManaPaymentChoice,
};

use crate::cards::VizierCardIndex;
use crate::events::project_batches;
use crate::handles::{ViewerStreamState, player_to_seat, seat_to_player};
use crate::project::project_observation;
use crate::prompt::{
    ActivePromptMapping, MappingKind, ObjectSelectionMode, build_active_prompt,
    build_attacker_defender, build_target_selection, is_in_flight_announcement,
};

fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn shuffle_slice<T>(items: &mut [T], seed: u64) {
    let mut rng = seed;
    let n = items.len();
    for i in (1..n).rev() {
        let j = usize::try_from(splitmix64_next(&mut rng) % ((i as u64) + 1)).unwrap_or(0);
        items.swap(i, j);
    }
}

/// Loads the default Vizier card pack (or `VIZIER_CARDPACK_DIR` when set).
///
/// # Errors
/// Returns [`VizierHostInitError`] if the Vizier card pack cannot be loaded.
pub fn load_default_pack() -> Result<CardPack, VizierHostInitError> {
    if let Ok(custom) = std::env::var("VIZIER_CARDPACK_DIR") {
        return CardPack::load(&PathBuf::from(custom), None).map_err(|e| {
            VizierHostInitError(format!("failed to load VIZIER_CARDPACK_DIR: {e:?}"))
        });
    }
    CardPack::supported_playtest().map_err(|e| {
        VizierHostInitError(format!(
            "failed to load Vizier supported_playtest pack: {e:?}"
        ))
    })
}

/// Stateful `magic-table/v1` Host Engine backed by Vizier.
pub struct VizierTableHost {
    pack: CardPack,
    card_index: VizierCardIndex,
    catalog: CardCatalog,
    catalog_digest: String,
    games: BTreeMap<String, VizierGame>,
}

struct VizierGame {
    game_id: String,
    match_id: MatchId,
    num_seats: u8,
    starting_life: i32,
    emit_public_view: bool,
    engine: MagicEngine,
    next_command_id: u64,
    published_batches: usize,
    viewer_states: Vec<ViewerStreamState>,
    public_state: Option<ViewerStreamState>,
    last_seat_bundles: BTreeMap<SeatId, ViewerProjectionBundle>,
    last_public_bundle: Option<ViewerProjectionBundle>,
    active_prompt: Option<ActivePromptMapping>,
    decision_seq: u64,
    in_flight_actor: Option<SeatId>,
    finished: bool,
    winners: Vec<SeatId>,
    terminal_reason: Option<TerminalReason>,
}

/// Typed initialization error for [`VizierTableHost`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VizierHostInitError(pub String);

impl std::fmt::Display for VizierHostInitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for VizierHostInitError {}

impl VizierTableHost {
    /// Creates a new Vizier host by loading the pinned playtest card pack once.
    ///
    /// # Errors
    /// Returns [`VizierHostInitError`] if the Vizier card pack cannot be loaded.
    pub fn new() -> Result<Self, VizierHostInitError> {
        let pack = load_default_pack()?;
        let card_index = VizierCardIndex::from_pack(&pack);
        let hash_bytes = pack.canonical_hash();
        let catalog_digest = format!("sha256:vizier-pack-{hash_bytes:?}");
        Ok(Self {
            pack,
            card_index,
            catalog: CardCatalog::builtin(),
            catalog_digest,
            games: BTreeMap::new(),
        })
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
            supported_formats: vec![
                "freeform".to_owned(),
                "standard".to_owned(),
                "modern".to_owned(),
                "legacy".to_owned(),
                "vintage".to_owned(),
                "pauper".to_owned(),
                "commander".to_owned(),
            ],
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

    /// Runs the blocking NDJSON stdio host loop until EOF.
    ///
    /// # Errors
    /// Returns a transport error on malformed framing or broken I/O.
    pub fn run_transport<T: SyncTransport>(
        &mut self,
        transport: &mut T,
    ) -> Result<(), TransportError> {
        loop {
            let req: RunnerToHostMessage = match transport.recv_json() {
                Ok(msg) => msg,
                Err(TransportError::Eof) => return Ok(()),
                Err(err) => return Err(err),
            };
            let reply = self.handle(req);
            transport.send_json(&reply)?;
        }
    }

    pub fn handle(&mut self, msg: RunnerToHostMessage) -> HostToRunnerMessage {
        match msg {
            RunnerToHostMessage::Hello { .. } => HostToRunnerMessage::HelloHostAck {
                protocol: PROTOCOL_VERSION.to_owned(),
                minor: PROTOCOL_MINOR,
                capabilities: self.capabilities(),
            },
            RunnerToHostMessage::ValidateDeck {
                request_id,
                format: _,
                deck,
            } => self.handle_validate_deck(request_id, &deck),
            RunnerToHostMessage::NewGame {
                game_id,
                format: _,
                host_seed,
                decks,
                starting_life,
                mana_mode: _,
                combat_damage_mode: _,
                emit_public_view,
            } => self.handle_new_game(game_id, host_seed, &decks, starting_life, emit_public_view),
            RunnerToHostMessage::Step {
                game_id,
                actor_seat,
                answer,
            } => self.handle_step(&game_id, actor_seat, answer),
            RunnerToHostMessage::ForceForfeit {
                game_id,
                seat,
                cause: _,
            } => self.handle_forfeit(&game_id, seat),
            RunnerToHostMessage::CloseGame { game_id } => {
                self.games.remove(&game_id);
                HostToRunnerMessage::GameClosed { game_id }
            }
        }
    }

    fn resolve_def(&self, card: &magic_table_proto::CardRef) -> Option<vizier_core::CardDefId> {
        self.card_index.resolve(&self.pack, card)
    }

    fn handle_validate_deck(&self, request_id: String, deck: &DeckSpec) -> HostToRunnerMessage {
        let mut valid = true;
        let mut card_statuses = Vec::new();
        for card in deck
            .main
            .iter()
            .map(|e| &e.card)
            .chain(deck.sideboard.iter().map(|e| &e.card))
            .chain(deck.commanders.iter())
            .chain(deck.companion.iter())
        {
            let support = if self.resolve_def(card).is_some() {
                CardSupportStatus::Ok
            } else {
                valid = false;
                CardSupportStatus::UnknownCard
            };
            card_statuses.push(CardValidationEntry {
                card: card.clone(),
                support,
            });
        }
        HostToRunnerMessage::ValidateDeckResult {
            request_id,
            valid,
            card_statuses,
        }
    }

    fn handle_new_game(
        &mut self,
        game_id: String,
        host_seed: u64,
        decks: &[DeckSpec],
        starting_life: i32,
        emit_public_view: bool,
    ) -> HostToRunnerMessage {
        if decks.len() < 2 || decks.len() > 8 {
            return HostToRunnerMessage::StepRejected {
                game_id,
                decision_seq: 0,
                interaction_id: InteractionId("init".to_owned()),
                reason_code: RejectionReasonCode::ConstraintUnsatisfied,
                detail: format!("vizier supports 2..=8 seats, got {}", decks.len()),
            };
        }

        let mut player_topos = Vec::with_capacity(decks.len());
        let mut player_decks = Vec::with_capacity(decks.len());
        for (idx, deck) in decks.iter().enumerate() {
            let seat = SeatId(u8::try_from(idx).unwrap_or(0));
            let pid = seat_to_player(seat);
            let mut defs = Vec::new();
            for entry in &deck.main {
                let Some(def) = self.resolve_def(&entry.card) else {
                    return HostToRunnerMessage::StepRejected {
                        game_id,
                        decision_seq: 0,
                        interaction_id: InteractionId("init".to_owned()),
                        reason_code: RejectionReasonCode::ConstraintUnsatisfied,
                        detail: format!("unknown card '{}'", entry.card.full_name),
                    };
                };
                for _ in 0..entry.count {
                    defs.push(def);
                }
            }
            let seat_seed = host_seed ^ (u64::from(seat.0) + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            shuffle_slice(&mut defs, seat_seed);

            player_topos.push(PlayerTopology {
                seat: VSeatId(u32::from(seat.0)),
                player: pid,
                starting_life: CheckedI64::from(i64::from(starting_life)),
            });
            player_decks.push((pid, defs));
        }

        let topology = TopologyDescriptor {
            players: player_topos,
            teams: Vec::new(),
            active_player: PlayerId(1),
            enabled_shared_zones: BTreeSet::from([
                VZone::Battlefield,
                VZone::Exile,
                VZone::Command,
            ]),
        };

        let mut seed_bytes = [0_u8; 32];
        let mut s = host_seed;
        for chunk in seed_bytes.as_chunks_mut::<8>().0 {
            chunk.copy_from_slice(&splitmix64_next(&mut s).to_le_bytes());
        }
        let mut match_bytes = [0_u8; 16];
        match_bytes[0..8].copy_from_slice(&host_seed.to_le_bytes());
        match_bytes[8..16].copy_from_slice(&(decks.len() as u64).to_le_bytes());
        let match_id = MatchId(match_bytes);

        let mut engine = match MagicEngine::new_complete_with_topology(
            match_id,
            seed_bytes,
            self.pack.clone(),
            &topology,
            player_decks,
            7,
        ) {
            Ok(e) => e,
            Err(err) => {
                return HostToRunnerMessage::StepRejected {
                    game_id,
                    decision_seq: 0,
                    interaction_id: InteractionId("init".to_owned()),
                    reason_code: RejectionReasonCode::ConstraintUnsatisfied,
                    detail: format!("vizier setup failed: {err:?}"),
                };
            }
        };
        engine.set_execution_mode(ExecutionMode::Production);

        let num_seats = u8::try_from(decks.len()).unwrap_or(2);
        let viewer_states = (0..num_seats)
            .map(|i| ViewerStreamState::new(Some(SeatId(i))))
            .collect();
        let public_state = emit_public_view.then(|| ViewerStreamState::new(None));
        let initial_batches = engine.batches().len();

        let mut vg = VizierGame {
            game_id: game_id.clone(),
            match_id,
            num_seats,
            starting_life,
            emit_public_view,
            engine,
            next_command_id: 2,
            published_batches: initial_batches,
            viewer_states,
            public_state,
            last_seat_bundles: BTreeMap::new(),
            last_public_bundle: None,
            active_prompt: None,
            decision_seq: 0,
            in_flight_actor: None,
            finished: false,
            winners: Vec::new(),
            terminal_reason: None,
        };
        vg.sync_terminal();
        let reply = vg.build_step_result(true, &self.pack, &self.catalog);
        self.games.insert(game_id, vg);
        reply
    }

    fn handle_step(
        &mut self,
        game_id: &str,
        actor_seat: SeatId,
        answer: DecisionAnswer,
    ) -> HostToRunnerMessage {
        let Some(game) = self.games.get_mut(game_id) else {
            return HostToRunnerMessage::StepRejected {
                game_id: game_id.to_owned(),
                decision_seq: 0,
                interaction_id: InteractionId("missing".to_owned()),
                reason_code: RejectionReasonCode::StaleInteractionId,
                detail: format!("unknown game_id '{game_id}'"),
            };
        };
        game.apply_wire_answer(actor_seat, answer, &self.pack, &self.catalog)
    }

    fn handle_forfeit(&mut self, game_id: &str, seat: SeatId) -> HostToRunnerMessage {
        let Some(game) = self.games.get_mut(game_id) else {
            return HostToRunnerMessage::StepRejected {
                game_id: game_id.to_owned(),
                decision_seq: 0,
                interaction_id: InteractionId("missing".to_owned()),
                reason_code: RejectionReasonCode::StaleInteractionId,
                detail: format!("unknown game_id '{game_id}'"),
            };
        };
        game.concede_seat(seat, &self.pack, &self.catalog)
    }
}

impl VizierGame {
    fn make_meta(&mut self, subject: PlayerId, authority: PlayerId) -> MagicCommandMeta {
        let command_id = if let Some(parent) = self.engine.pending_command_id() {
            parent
        } else {
            let id = ClientCommandId(self.next_command_id);
            self.next_command_id = self.next_command_id.saturating_add(1);
            id
        };
        MagicCommandMeta {
            match_id: self.match_id,
            command_id,
            actor: ActorId(u64::from(authority.0)),
            player: subject,
            base_revision: self.engine.state().revision(),
            origin: CommandOrigin::Player,
        }
    }

    fn sync_terminal(&mut self) {
        let mut proj = vizier_magic::ViewerProjection::new(PlayerId(1), 1);
        let view = self.engine.project_with(&mut proj);
        if let Some(term) = view.terminal {
            self.finished = true;
            self.winners = term.winners.into_iter().map(player_to_seat).collect();
            self.terminal_reason = Some(if self.winners.is_empty() {
                TerminalReason::Draw
            } else if term.reason == vizier_magic::state::EndReason::Concession {
                TerminalReason::Conceded
            } else {
                TerminalReason::RulesOutcome
            });
        }
    }

    fn concede_seat(
        &mut self,
        seat: SeatId,
        pack: &CardPack,
        catalog: &CardCatalog,
    ) -> HostToRunnerMessage {
        if self.finished {
            return self.build_step_result(false, pack, catalog);
        }
        let pid = seat_to_player(seat);
        let meta = MagicCommandMeta {
            match_id: self.match_id,
            command_id: ClientCommandId(self.next_command_id),
            actor: ActorId(u64::from(pid.0)),
            player: pid,
            base_revision: self.engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        self.next_command_id = self.next_command_id.saturating_add(1);
        let _ = self.engine.submit(meta, MagicCommand::Concede);
        self.in_flight_actor = None;
        self.sync_terminal();
        if !self.finished && self.num_seats == 2 {
            self.finished = true;
            self.winners = vec![SeatId(1 - seat.0)];
            self.terminal_reason = Some(TerminalReason::Conceded);
        }
        self.build_step_result(false, pack, catalog)
    }

    fn reject(&self, code: RejectionReasonCode, detail: String) -> HostToRunnerMessage {
        let (decision_seq, interaction_id) = self.active_prompt.as_ref().map_or_else(
            || (self.decision_seq, InteractionId("none".to_owned())),
            |m| (m.prompt.decision_seq, m.prompt.interaction_id.clone()),
        );
        HostToRunnerMessage::StepRejected {
            game_id: self.game_id.clone(),
            decision_seq,
            interaction_id,
            reason_code: code,
            detail,
        }
    }

    fn apply_wire_answer(
        &mut self,
        actor_seat: SeatId,
        answer: DecisionAnswer,
        pack: &CardPack,
        catalog: &CardCatalog,
    ) -> HostToRunnerMessage {
        if self.finished {
            return self.reject(
                RejectionReasonCode::StaleInteractionId,
                "game is already finished".to_owned(),
            );
        }
        let Some(mapping) = self.active_prompt.clone() else {
            return self.reject(
                RejectionReasonCode::StaleInteractionId,
                "no active prompt".to_owned(),
            );
        };
        if mapping.prompt.controller_seat != actor_seat {
            return self.reject(
                RejectionReasonCode::UnauthorizedSeat,
                format!(
                    "expected seat {}, got seat {}",
                    mapping.prompt.controller_seat.0, actor_seat.0
                ),
            );
        }

        match answer {
            DecisionAnswer::Concede => self.concede_seat(actor_seat, pack, catalog),
            DecisionAnswer::Cancel { interaction_id } => {
                if interaction_id != mapping.prompt.interaction_id {
                    return self.reject(
                        RejectionReasonCode::StaleInteractionId,
                        "stale interaction_id on Cancel".to_owned(),
                    );
                }
                let Some(cancel_cmd) = mapping.cancel_command else {
                    return self.reject(
                        RejectionReasonCode::NotCancelable,
                        "prompt is not cancelable".to_owned(),
                    );
                };
                let meta = self.make_meta(mapping.subject, mapping.authority);
                let outcome = self.engine.submit(meta, cancel_cmd);
                match outcome {
                    MagicOutcome::Rejected(r) => {
                        return self.reject(
                            RejectionReasonCode::ConstraintUnsatisfied,
                            format!("vizier rejected cancel: {r:?}"),
                        );
                    }
                    MagicOutcome::Faulted(f) => {
                        return self.reject(
                            RejectionReasonCode::ConstraintUnsatisfied,
                            format!("vizier faulted on cancel: {f:?}"),
                        );
                    }
                    MagicOutcome::DecisionAborted
                    | MagicOutcome::Committed(_)
                    | MagicOutcome::WorkYield(_)
                    | MagicOutcome::SuspendedValueChoice(_)
                    | MagicOutcome::SuspendedVariables(_)
                    | MagicOutcome::SuspendedModes(_)
                    | MagicOutcome::Suspended(_)
                    | MagicOutcome::SuspendedObjectChoice(_)
                    | MagicOutcome::SuspendedTapState(_)
                    | MagicOutcome::SuspendedBasicLandType(_)
                    | MagicOutcome::SuspendedTextWord(_)
                    | MagicOutcome::SuspendedManaAbility(_)
                    | MagicOutcome::SuspendedDamageOrder(_)
                    | MagicOutcome::SuspendedReplacement(_)
                    | MagicOutcome::SuspendedObjectGroup(_)
                    | MagicOutcome::SuspendedProliferate(_)
                    | MagicOutcome::SuspendedVenture(_)
                    | MagicOutcome::SuspendedComponent(_)
                    | MagicOutcome::SuspendedDiscardPlacement(_)
                    | MagicOutcome::SuspendedPayment(_) => {}
                }
                let actor = self.in_flight_actor.take().unwrap_or(actor_seat);
                self.build_step_result_silent(actor, false, pack, catalog)
            }
            DecisionAnswer::Submit {
                interaction_id,
                payload,
            } => {
                if interaction_id != mapping.prompt.interaction_id {
                    return self.reject(
                        RejectionReasonCode::StaleInteractionId,
                        format!(
                            "expected '{}', got '{}'",
                            mapping.prompt.interaction_id.0, interaction_id.0
                        ),
                    );
                }
                self.apply_submit(&mapping, actor_seat, payload, pack, catalog)
            }
        }
    }

    fn apply_submit(
        &mut self,
        mapping: &ActivePromptMapping,
        actor_seat: SeatId,
        payload: AnswerSpec,
        pack: &CardPack,
        catalog: &CardCatalog,
    ) -> HostToRunnerMessage {
        let cmd = match self.decode_command(&mapping.kind, payload) {
            Ok(c) => c,
            Err(rej) => return *rej,
        };
        let is_mulligan = matches!(cmd, MagicCommand::Mulligan);
        let meta = self.make_meta(mapping.subject, mapping.authority);
        let mut outcome = self.engine.submit(meta, cmd.clone());
        while matches!(outcome, MagicOutcome::WorkYield(_)) {
            outcome = self.engine.submit(meta, cmd.clone());
        }
        match outcome {
            MagicOutcome::Rejected(r) => {
                return self.reject(
                    RejectionReasonCode::ConstraintUnsatisfied,
                    format!("vizier rejected command: {r:?}"),
                );
            }
            MagicOutcome::Faulted(f) => {
                return self.reject(
                    RejectionReasonCode::ConstraintUnsatisfied,
                    format!("vizier faulted: {f:?}"),
                );
            }
            MagicOutcome::Committed(_)
            | MagicOutcome::DecisionAborted
            | MagicOutcome::WorkYield(_)
            | MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::SuspendedVariables(_)
            | MagicOutcome::SuspendedModes(_)
            | MagicOutcome::Suspended(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedTapState(_)
            | MagicOutcome::SuspendedBasicLandType(_)
            | MagicOutcome::SuspendedTextWord(_)
            | MagicOutcome::SuspendedManaAbility(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::SuspendedReplacement(_)
            | MagicOutcome::SuspendedObjectGroup(_)
            | MagicOutcome::SuspendedProliferate(_)
            | MagicOutcome::SuspendedVenture(_)
            | MagicOutcome::SuspendedComponent(_)
            | MagicOutcome::SuspendedDiscardPlacement(_)
            | MagicOutcome::SuspendedPayment(_) => {}
        }

        if is_mulligan {
            for vs in &mut self.viewer_states {
                vs.on_shuffle(actor_seat);
            }
            if let Some(ps) = self.public_state.as_mut() {
                ps.on_shuffle(actor_seat);
            }
        }

        self.sync_terminal();
        if !self.finished && is_in_flight_announcement(&self.engine, actor_seat) {
            if self.in_flight_actor.is_none() {
                self.in_flight_actor = Some(actor_seat);
            }
            return self.build_step_result_silent(actor_seat, true, pack, catalog);
        }

        self.in_flight_actor = None;
        self.build_step_result(false, pack, catalog)
    }

    fn decode_command(
        &self,
        kind: &MappingKind,
        payload: AnswerSpec,
    ) -> Result<MagicCommand, Box<HostToRunnerMessage>> {
        self.decode_command_inner(kind, payload).map_err(Box::new)
    }

    #[expect(
        clippy::result_large_err,
        reason = "boxed immediately by decode_command"
    )]
    fn decode_command_inner(
        &self,
        kind: &MappingKind,
        payload: AnswerSpec,
    ) -> Result<MagicCommand, HostToRunnerMessage> {
        match (kind, payload) {
            (MappingKind::Discrete(map), AnswerSpec::Choose { choice_id }) => {
                map.get(&choice_id).cloned().ok_or_else(|| {
                    self.reject(
                        RejectionReasonCode::UnknownChoiceOrHandle,
                        format!("unknown choice_id '{}'", choice_id.0),
                    )
                })
            }
            (
                MappingKind::Targets {
                    decision_id,
                    revision,
                    slots,
                },
                AnswerSpec::Targets { slots: picks },
            ) => {
                let mut groups = Vec::with_capacity(slots.len());
                for (sidx, slot) in slots.iter().enumerate() {
                    let mut chosen = Vec::new();
                    if let Some(pick) = picks.iter().find(|p| usize::from(p.slot_id) == sidx) {
                        for cid in &pick.picks {
                            let Some(&t) = slot.by_choice.get(cid) else {
                                return Err(self.reject(
                                    RejectionReasonCode::UnknownChoiceOrHandle,
                                    format!("unknown target choice_id '{}'", cid.0),
                                ));
                            };
                            chosen.push(t);
                        }
                    }
                    if chosen.len() < slot.min || chosen.len() > slot.max {
                        return Err(self.reject(
                            RejectionReasonCode::ConstraintUnsatisfied,
                            format!(
                                "slot {sidx} expects {}..={} targets, got {}",
                                slot.min,
                                slot.max,
                                chosen.len()
                            ),
                        ));
                    }
                    groups.push(build_target_selection(slot, chosen));
                }
                Ok(MagicCommand::ChooseTargets {
                    decision_id: *decision_id,
                    decision_revision: *revision,
                    groups,
                })
            }
            (
                MappingKind::Objects {
                    decision_id,
                    revision,
                    by_choice,
                    min,
                    max,
                    mode,
                },
                AnswerSpec::Objects { choice_ids },
            ) => {
                if choice_ids.len() < *min || choice_ids.len() > *max {
                    return Err(self.reject(
                        RejectionReasonCode::ConstraintUnsatisfied,
                        format!("expected {min}..={max} objects, got {}", choice_ids.len()),
                    ));
                }
                let mut objs = Vec::with_capacity(choice_ids.len());
                for cid in &choice_ids {
                    let Some(&oid) = by_choice.get(cid) else {
                        return Err(self.reject(
                            RejectionReasonCode::UnknownChoiceOrHandle,
                            format!("unknown object choice_id '{}'", cid.0),
                        ));
                    };
                    objs.push(oid);
                }
                match mode {
                    ObjectSelectionMode::Group => Ok(MagicCommand::ChooseObjectGroup {
                        decision_id: *decision_id,
                        decision_revision: *revision,
                        objects: objs,
                    }),
                    ObjectSelectionMode::SingleChoice { sentinel } => {
                        if let Some(&first) = objs.first() {
                            Ok(MagicCommand::ChooseObject {
                                decision_id: *decision_id,
                                decision_revision: *revision,
                                object: first,
                            })
                        } else if let Some(sent) = sentinel {
                            Ok(MagicCommand::ChooseObject {
                                decision_id: *decision_id,
                                decision_revision: *revision,
                                object: *sent,
                            })
                        } else {
                            Ok(MagicCommand::DecisionCancellation {
                                decision_id: *decision_id,
                                decision_revision: *revision,
                            })
                        }
                    }
                    ObjectSelectionMode::DiscardPlacement => {
                        Ok(MagicCommand::ChooseDiscardPlacement {
                            decision_id: *decision_id,
                            decision_revision: *revision,
                            library_top: objs,
                        })
                    }
                }
            }
            (
                MappingKind::PayMana {
                    decision_id,
                    revision,
                    auto_pay_available,
                },
                AnswerSpec::Mana(_),
            ) => {
                if !auto_pay_available {
                    return Ok(MagicCommand::ChoosePayment {
                        decision_id: *decision_id,
                        decision_revision: *revision,
                        choice: ManaPaymentChoice::Cancel,
                    });
                }
                Ok(MagicCommand::ChoosePayment {
                    decision_id: *decision_id,
                    decision_revision: *revision,
                    choice: ManaPaymentChoice::auto_pay(),
                })
            }
            (
                MappingKind::Attackers {
                    handle_to_obj,
                    default_defender,
                },
                AnswerSpec::Attackers { attacks, bands: _ },
            ) => {
                let mut attackers = Vec::with_capacity(attacks.len());
                let mut attacker_defenders = Vec::with_capacity(attacks.len());
                for pick in &attacks {
                    let Some(&oid) = handle_to_obj.get(&pick.attacker) else {
                        return Err(self.reject(
                            RejectionReasonCode::UnknownChoiceOrHandle,
                            format!("unknown attacker handle {}", pick.attacker),
                        ));
                    };
                    let Some(ad) = build_attacker_defender(oid, pick.target, handle_to_obj) else {
                        return Err(self.reject(
                            RejectionReasonCode::UnknownChoiceOrHandle,
                            "unknown attack target handle".to_owned(),
                        ));
                    };
                    attackers.push(oid);
                    attacker_defenders.push(ad);
                }
                Ok(MagicCommand::DeclareAttackers {
                    attacker_defenders,
                    attackers,
                    defender: *default_defender,
                    bands: Vec::new(),
                })
            }
            (MappingKind::Blockers { handle_to_obj }, AnswerSpec::Blockers { blocks }) => {
                let mut out = Vec::new();
                for pick in &blocks {
                    let Some(&blocker) = handle_to_obj.get(&pick.blocker) else {
                        return Err(self.reject(
                            RejectionReasonCode::UnknownChoiceOrHandle,
                            format!("unknown blocker handle {}", pick.blocker),
                        ));
                    };
                    for &atk in &pick.attackers {
                        let Some(&attacker) = handle_to_obj.get(&atk) else {
                            return Err(self.reject(
                                RejectionReasonCode::UnknownChoiceOrHandle,
                                format!("unknown attacker handle {atk}"),
                            ));
                        };
                        out.push(BlockAssignment { blocker, attacker });
                    }
                }
                Ok(MagicCommand::DeclareBlockers { blocks: out })
            }
            (
                MappingKind::TriggerOrder {
                    decision_id,
                    revision,
                    by_choice,
                },
                AnswerSpec::Order { choice_ids },
            ) => {
                let mut top_first = Vec::with_capacity(choice_ids.len());
                for cid in &choice_ids {
                    let Some(&id) = by_choice.get(cid) else {
                        return Err(self.reject(
                            RejectionReasonCode::UnknownChoiceOrHandle,
                            format!("unknown trigger choice_id '{}'", cid.0),
                        ));
                    };
                    top_first.push(id);
                }
                // Protocol uses FirstResolvesFirst; Vizier expects bottom-to-top placement order.
                top_first.reverse();
                Ok(MagicCommand::ChooseTriggerOrder {
                    decision_id: *decision_id,
                    decision_revision: *revision,
                    order: top_first,
                })
            }
            (
                MappingKind::Discrete(_)
                | MappingKind::Targets { .. }
                | MappingKind::Objects { .. }
                | MappingKind::PayMana { .. }
                | MappingKind::Attackers { .. }
                | MappingKind::Blockers { .. }
                | MappingKind::TriggerOrder { .. },
                AnswerSpec::Choose { .. }
                | AnswerSpec::Modes { .. }
                | AnswerSpec::Numbers { .. }
                | AnswerSpec::Targets { .. }
                | AnswerSpec::Amounts { .. }
                | AnswerSpec::Mana(_)
                | AnswerSpec::Objects { .. }
                | AnswerSpec::Arrange { .. }
                | AnswerSpec::Order { .. }
                | AnswerSpec::Attackers { .. }
                | AnswerSpec::Blockers { .. }
                | AnswerSpec::CombatDamage { .. }
                | AnswerSpec::Value { .. }
                | AnswerSpec::MatchControl { .. },
            ) => Err(self.reject(
                RejectionReasonCode::MismatchedPayloadKind,
                "answer payload does not match prompt spec".to_owned(),
            )),
        }
    }

    fn build_step_result(
        &mut self,
        is_initial: bool,
        pack: &CardPack,
        catalog: &CardCatalog,
    ) -> HostToRunnerMessage {
        let batches = self.engine.batches();
        let new_batches = if is_initial || self.published_batches >= batches.len() {
            &[][..]
        } else {
            &batches[self.published_batches..]
        };
        let owned_batches = new_batches.to_vec();
        self.published_batches = self.engine.batches().len();

        let mut seat_views = BTreeMap::new();
        for s in 0..self.num_seats {
            let vstate = &mut self.viewer_states[usize::from(s)];
            let events = project_batches(&self.engine, &owned_batches, pack, catalog, vstate);
            let obs = project_observation(
                &self.engine,
                pack,
                catalog,
                self.starting_life,
                vstate,
                None,
            );
            let cursor = vstate.advance_cursor(&events, is_initial);
            seat_views.insert(
                SeatId(s),
                ViewerProjectionBundle {
                    cursor,
                    events,
                    observation: obs,
                },
            );
        }

        let public_view = if self.emit_public_view
            && let Some(pstate) = self.public_state.as_mut()
        {
            let events = project_batches(&self.engine, &owned_batches, pack, catalog, pstate);
            let obs = project_observation(
                &self.engine,
                pack,
                catalog,
                self.starting_life,
                pstate,
                None,
            );
            let cursor = pstate.advance_cursor(&events, is_initial);
            Some(Box::new(ViewerProjectionBundle {
                cursor,
                events,
                observation: obs,
            }))
        } else {
            None
        };

        self.last_seat_bundles = seat_views.clone();
        self.last_public_bundle = public_view.as_deref().cloned();

        let prompts = self.collect_prompts(pack, catalog);

        HostToRunnerMessage::StepResult {
            game_id: self.game_id.clone(),
            seat_views,
            public_view,
            prompts,
            silent_seats: Vec::new(),
            finished: self.finished,
            winners: self.winners.clone(),
            terminal_reason: self.terminal_reason,
        }
    }

    fn build_step_result_silent(
        &mut self,
        actor: SeatId,
        mark_in_flight: bool,
        pack: &CardPack,
        catalog: &CardCatalog,
    ) -> HostToRunnerMessage {
        let ann = mark_in_flight.then(|| InFlightAnnouncement {
            announcement_id: format!("vz-ann-{}", self.decision_seq + 1),
            source_handle: None,
            card: None,
            cast_method: Some(CastMethodTag::Normal),
        });
        let mut seat_views = BTreeMap::new();
        let mut silent_seats = Vec::new();
        for s in 0..self.num_seats {
            let sid = SeatId(s);
            if sid == actor {
                let vstate = &mut self.viewer_states[usize::from(s)];
                let obs = project_observation(
                    &self.engine,
                    pack,
                    catalog,
                    self.starting_life,
                    vstate,
                    ann.clone(),
                );
                let cursor = vstate.current_cursor();
                seat_views.insert(
                    sid,
                    ViewerProjectionBundle {
                        cursor,
                        events: Vec::new(),
                        observation: obs,
                    },
                );
            } else {
                silent_seats.push(sid);
                if let Some(prev) = self.last_seat_bundles.get(&sid) {
                    let mut frozen = prev.clone();
                    frozen.events.clear();
                    frozen.cursor.prev_seq = frozen.cursor.seq;
                    seat_views.insert(sid, frozen);
                }
            }
        }
        let public_view = self.last_public_bundle.clone().map(|mut prev| {
            prev.events.clear();
            prev.cursor.prev_seq = prev.cursor.seq;
            Box::new(prev)
        });

        let prompts = self.collect_prompts(pack, catalog);

        HostToRunnerMessage::StepResult {
            game_id: self.game_id.clone(),
            seat_views,
            public_view,
            prompts,
            silent_seats,
            finished: self.finished,
            winners: self.winners.clone(),
            terminal_reason: self.terminal_reason,
        }
    }

    fn collect_prompts(
        &mut self,
        pack: &CardPack,
        catalog: &CardCatalog,
    ) -> Vec<magic_table_proto::DecisionPrompt> {
        if self.finished {
            self.active_prompt = None;
            return Vec::new();
        }
        let Some(mapping) = build_active_prompt(
            &self.engine,
            pack,
            catalog,
            self.num_seats,
            &mut self.viewer_states,
            &mut self.decision_seq,
        ) else {
            self.active_prompt = None;
            return Vec::new();
        };
        let prompt = mapping.prompt.clone();
        self.active_prompt = Some(mapping);
        vec![prompt]
    }
}
