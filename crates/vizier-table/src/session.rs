#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! The table's side of one game over an engine that the caller owns.
//!
//! A [`TableSession`] holds what the protocol needs and the engine does not
//! have: each viewer's object handles and event cursor, what each viewer was
//! last shown, and the number of the open prompt. It never changes the
//! engine. One decision goes around like this:
//!
//! 1. [`TableSession::observe`] gives every viewer its new events and view,
//!    and the prompt that is now open.
//! 2. The seat's answer arrives. [`TableSession::decode`] turns it into one
//!    engine command.
//! 3. The caller submits the command, through its own journal if it has one.
//!    When the engine refuses it, [`TableSession::refusal`] is the reply to
//!    the seat. Otherwise the caller goes back to step 1.
//!
//! # One answer, one command
//!
//! Every wire answer is exactly one engine command. A cast that needs modes,
//! targets and a payment asks for them in prompts of their own, and each of
//! their answers is again one command. There is nothing to continue after
//! `decode`, and the caller must observe before it decodes the next answer.
//! [`MagicEngine::submit`] finishes all work of a command. A caller that
//! submits in slices must finish the command before it observes.
//!
//! # Leaving memory
//!
//! [`TableSession::decode`] and [`TableSession::concede`] change nothing, so
//! only `observe` makes new bytes to save. A session from
//! [`TableSession::from_bytes`] goes on as the saved one would have, whether
//! the engine stands where it was observed or has since applied a command.
//! In the second case the engine must still hold the batches that were not
//! observed: observe before the journal is compacted.
//!
//! A caller that shortens the journal keeps what
//! [`TableSession::first_unshown_event`] asks for. A fixed number of batches
//! is not enough while a seat announces something long.

use std::collections::BTreeMap;

use magic_table_proto::messages::ViewerProjectionBundle;
use magic_table_proto::{
    CastMethodTag, DecisionAnswer, DecisionPrompt, HostToRunnerMessage, InFlightAnnouncement,
    InteractionId, RedactedEvent, RejectionReasonCode, SeatId, SeatObservation, StreamCursor,
    TerminalReason,
};
use serde::{Deserialize, Serialize};
use vizier_core::{ActorId, CanonicalHasher, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic::state::{CommittedBatch, EndReason, MagicEventKind, PlayerParticipation};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ViewerProjection,
};

use crate::answer::{Refusal, command_for};
use crate::decision_kind::DecisionKind;
use crate::events::project_batches;
use crate::handles::{MAX_SEATS, ViewerStreamState, player_to_seat, seat_to_player};
use crate::project::project_observation;
use crate::prompt::{ActivePromptMapping, build_active_prompt, is_in_flight_announcement};

#[path = "session_bytes.rs"]
mod bytes;

/// How a session presents its game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableOptions {
    /// Also keep a view for spectators, who have no seat.
    pub public_view: bool,
}

/// Why a session cannot work with the engine or the bytes it was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TableError {
    /// The engine's players are not numbered from one, or there are fewer
    /// than two or more than eight.
    UnsupportedSeats(Vec<PlayerId>),
    /// The engine plays another match.
    WrongMatch { expected: MatchId, actual: MatchId },
    /// The engine stands before the point the session has observed.
    EngineBehind { observed: u64, actual: u64 },
    /// The engine reached the observed revision through other events.
    OtherHistory { revision: u64 },
    /// The game goes on, but the engine waits for something that the session
    /// cannot ask a seat for. No answer can move such a table, so its host
    /// must end it. Says what the engine waits for.
    NoPrompt(String),
    /// The engine dropped committed events that no viewer has seen yet.
    EventsNotRetained { next: u64 },
    /// A forfeit cannot end the game while these seats are in it.
    GameGoesOn(Vec<SeatId>),
    /// The engine has a command that it has not finished.
    CommandUnfinished,
    /// The bytes do not start as a saved session does.
    NotASession,
    /// The bytes are from a version of the format this build does not read.
    UnknownVersion(u8),
    /// The bytes are damaged.
    Malformed(String),
}

impl std::fmt::Display for TableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSeats(players) => {
                write!(f, "a table seats players 1 to n of 2 to 8, not {players:?}")
            }
            Self::WrongMatch { .. } => f.write_str("the engine plays another match"),
            Self::EngineBehind { observed, actual } => write!(
                f,
                "the session observed revision {observed} and the engine is at {actual}"
            ),
            Self::OtherHistory { revision } => write!(
                f,
                "the engine reached revision {revision} through other events"
            ),
            Self::NoPrompt(waiting) => {
                write!(
                    f,
                    "no seat can be asked for what the engine waits for: {waiting}"
                )
            }
            Self::EventsNotRetained { next } => {
                write!(f, "the engine no longer holds its events from {next} on")
            }
            Self::GameGoesOn(seats) => write!(f, "seats {seats:?} are still in the game"),
            Self::CommandUnfinished => f.write_str("the engine has an unfinished command"),
            Self::NotASession => f.write_str("the bytes are no table session"),
            Self::UnknownVersion(version) => {
                write!(f, "table session version {version} is unknown")
            }
            Self::Malformed(detail) => write!(f, "damaged table session: {detail}"),
        }
    }
}

impl std::error::Error for TableError {}

/// What every viewer receives after the engine moved, or again on request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableStep {
    /// The cursor, the new events and the view of each seat. Send a seat only
    /// its own entry.
    pub seat_views: BTreeMap<SeatId, ViewerProjectionBundle>,
    /// The same for spectators, when the session has a public view.
    pub public_view: Option<Box<ViewerProjectionBundle>>,
    /// The open prompt, or nothing when the game is over. It is private to
    /// its `controller_seat`.
    pub prompts: Vec<DecisionPrompt>,
    /// Seats that must not learn that anything happened: another seat is in
    /// the middle of an announcement. Their entries repeat the last view.
    pub silent_seats: Vec<SeatId>,
    /// Whether the game is over.
    pub finished: bool,
    /// The winners of a finished game; none in a draw.
    pub winners: Vec<SeatId>,
    /// How a finished game ended.
    pub terminal_reason: Option<TerminalReason>,
}

impl TableStep {
    /// The open prompt when `seat` is the one to answer it.
    #[must_use]
    pub fn prompt_for(&self, seat: SeatId) -> Option<&DecisionPrompt> {
        self.prompts
            .iter()
            .find(|prompt| prompt.controller_seat == seat)
    }

    /// The step as a host process reports it.
    #[must_use]
    pub fn into_message(self, game_id: String) -> HostToRunnerMessage {
        HostToRunnerMessage::StepResult {
            game_id,
            seat_views: self.seat_views,
            public_view: self.public_view,
            prompts: self.prompts,
            silent_seats: self.silent_seats,
            finished: self.finished,
            winners: self.winners,
            terminal_reason: self.terminal_reason,
        }
    }
}

/// One engine command, ready to submit.
///
/// The command ID comes from the prompt and the answer, and the ID of a
/// suspended command is that command's own. The same answer to the same
/// prompt so always has the same ID, and the engine applies it once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableCommand {
    pub meta: MagicCommandMeta,
    pub command: MagicCommand,
}

/// The reply to a seat whose answer was not taken. The open prompt stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRejection {
    pub decision_seq: u64,
    pub interaction_id: InteractionId,
    pub reason_code: RejectionReasonCode,
    /// Names the rule or the part of the answer at fault, and no card.
    pub detail: String,
}

impl TableRejection {
    /// The rejection as a host process reports it.
    #[must_use]
    pub fn into_message(self, game_id: String) -> HostToRunnerMessage {
        HostToRunnerMessage::StepRejected {
            game_id,
            decision_seq: self.decision_seq,
            interaction_id: self.interaction_id,
            reason_code: self.reason_code,
            detail: self.detail,
        }
    }
}

/// The table's side of one game. See the [module](self) for its use.
#[derive(Clone, Debug)]
pub struct TableSession {
    game_id: String,
    match_id: MatchId,
    seats: u8,
    options: TableOptions,
    /// One stream for each seat in order, then the public one if it is on.
    streams: Vec<ViewerStreamState>,
    /// What each stream was last shown openly, in the same order.
    shown: Vec<SeatObservation>,
    decision_seq: u64,
    served: Option<Served>,
    /// The open prompt with the commands behind its choices. It follows from
    /// the engine and is not saved.
    prompt: Option<ActivePromptMapping>,
}

/// The last observation: where the engine was and what came of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Served {
    at: Position,
    /// The first event that the viewers have not been sent.
    unsent: u64,
    delivery: Delivery,
    /// The seat that the open prompt asks.
    asked: Option<SeatId>,
    outcome: Option<Outcome>,
}

/// Where an engine stands. The choice digest tells apart the steps of one
/// suspended command, which commit nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Position {
    revision: u64,
    next_event: u64,
    history: [u8; 32],
    command: Option<u64>,
    choice: Option<[u8; 32]>,
}

/// Who receives what the last observation found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Delivery {
    /// Every viewer.
    Everyone,
    /// Only the seat that is announcing (rule 601.2i). Other viewers must not
    /// see an announcement before it is complete.
    Announcing { seat: SeatId, number: u64 },
    /// Only the seat that took its announcement back.
    Withdrawn { seat: SeatId },
}

impl Delivery {
    const fn only_seat(self) -> Option<SeatId> {
        match self {
            Self::Everyone => None,
            Self::Announcing { seat, .. } | Self::Withdrawn { seat } => Some(seat),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Outcome {
    winners: Vec<SeatId>,
    reason: TerminalReason,
}

impl Position {
    fn of(engine: &MagicEngine) -> Self {
        let state = engine.state();
        Self {
            revision: state.revision.0,
            next_event: state.next_event.0,
            history: state.event_chain_hash.0,
            command: engine.pending_command_id().map(|id| id.0),
            choice: engine.open_choice_digest().map(|digest| digest.0),
        }
    }

    /// Checks that the engine stands here or came through here.
    fn check_reached_by(&self, engine: &MagicEngine) -> Result<(), TableError> {
        let state = engine.state();
        if state.revision.0 < self.revision {
            return Err(TableError::EngineBehind {
                observed: self.revision,
                actual: state.revision.0,
            });
        }
        let history = if state.revision.0 == self.revision {
            Some(state.event_chain_hash)
        } else {
            engine
                .batches()
                .iter()
                .rev()
                .find(|batch| batch.revision.0 == self.revision)
                .map(|batch| batch.event_chain_hash)
        };
        if history.is_some_and(|history| history != Hash256(self.history)) {
            return Err(TableError::OtherHistory {
                revision: self.revision,
            });
        }
        Ok(())
    }
}

impl TableSession {
    /// Starts a session over `engine` where it stands. The first observation
    /// shows that position. Events from before it are not sent.
    ///
    /// The engine's card pack may hold the cards of this match only.
    ///
    /// # Errors
    /// Refuses an engine whose players are not numbered from one to at most
    /// eight: the seat of player `n` is `n - 1`.
    pub fn new(
        game_id: impl Into<String>,
        engine: &MagicEngine,
        options: TableOptions,
    ) -> Result<Self, TableError> {
        let players = engine.players();
        let in_order = (1..).zip(&players).all(|(n, player)| player.0 == n);
        let seats = u8::try_from(players.len()).unwrap_or(u8::MAX);
        if !in_order || !(2..=MAX_SEATS).contains(&players.len()) {
            return Err(TableError::UnsupportedSeats(players));
        }
        let mut streams: Vec<_> = (0..seats)
            .map(|seat| ViewerStreamState::new(Some(SeatId(seat))))
            .collect();
        if options.public_view {
            streams.push(ViewerStreamState::new(None));
        }
        Ok(Self {
            game_id: game_id.into(),
            match_id: engine.match_id(),
            seats,
            options,
            streams,
            shown: Vec::new(),
            decision_seq: 0,
            served: None,
            prompt: None,
        })
    }

    #[must_use]
    pub fn game_id(&self) -> &str {
        &self.game_id
    }

    #[must_use]
    pub const fn match_id(&self) -> MatchId {
        self.match_id
    }

    #[must_use]
    pub const fn seats(&self) -> u8 {
        self.seats
    }

    #[must_use]
    pub const fn options(&self) -> TableOptions {
        self.options
    }

    /// The prompt that is open since the last observation.
    #[must_use]
    pub fn prompt(&self) -> Option<&DecisionPrompt> {
        self.prompt.as_ref().map(|mapping| &mapping.prompt)
    }

    /// The first event that the session has not shown to everyone yet, or
    /// `None` before the first observation. The engine must keep its events
    /// from here on. They can go back many commands: while one seat announces
    /// something, the events wait for the others.
    #[must_use]
    pub fn first_unshown_event(&self) -> Option<u64> {
        self.served.as_ref().map(|served| served.unsent)
    }

    /// Whether the last observation found the game over.
    #[must_use]
    pub fn finished(&self) -> bool {
        self.served
            .as_ref()
            .is_some_and(|served| served.outcome.is_some())
    }

    /// Reads what the engine has done since the last call.
    ///
    /// When the engine has not moved, the step repeats the last one without
    /// its events: the same views, the same open prompt under the same
    /// number, and cursors whose `prev_seq` is their `seq`. Use that for a
    /// client that comes back.
    ///
    /// While one seat announces a spell or ability, the others are in
    /// [`TableStep::silent_seats`] and their events wait for the step in
    /// which the announcement is complete.
    ///
    /// # Errors
    /// Refuses the engine of another match, one that is behind this session
    /// or has another history, one with an unfinished command, and one that
    /// no longer holds the events since the last observation. The session is
    /// unchanged then.
    pub fn observe(&mut self, engine: &MagicEngine) -> Result<TableStep, TableError> {
        self.check_engine(engine)?;
        let ended = self
            .served
            .as_ref()
            .and_then(|served| served.outcome.clone());
        self.advance(engine, outcome(engine).or(ended))
    }

    /// Ends the game on the table when `seat` leaves and only one other seat
    /// is still in it, without the engine.
    ///
    /// Submit [`TableSession::concede`] first. This is for an engine that
    /// refuses the concession, so that a fault cannot hold a table open. The
    /// engine's own game then has no end, and the caller must not submit
    /// more commands to it.
    ///
    /// # Errors
    /// Refuses when more than one other seat is still in the game, and the
    /// engines that [`TableSession::observe`] refuses.
    pub fn forfeit(&mut self, engine: &MagicEngine, seat: SeatId) -> Result<TableStep, TableError> {
        self.check_engine(engine)?;
        if self.finished() {
            return self.observe(engine);
        }
        let remaining: Vec<SeatId> = (0..self.seats)
            .map(SeatId)
            .filter(|&other| other != seat && in_game(engine, other))
            .collect();
        if remaining.len() != 1 {
            return Err(TableError::GameGoesOn(remaining));
        }
        let end = Outcome {
            winners: remaining,
            reason: TerminalReason::Conceded,
        };
        self.advance(engine, Some(outcome(engine).unwrap_or(end)))
    }

    fn advance(
        &mut self,
        engine: &MagicEngine,
        outcome: Option<Outcome>,
    ) -> Result<TableStep, TableError> {
        let at = Position::of(engine);
        let same = |served: &mut Served| served.at == at && served.outcome == outcome;
        if let Some(served) = self.served.take_if(same) {
            let views = self.views(engine, served.delivery, None);
            let step = self.step(views, &served);
            self.served = Some(served);
            return Ok(step);
        }
        let before = self.clone();
        let first = self.served.is_none();
        let unsent = match &self.served {
            Some(served) => batches_from(engine, served.unsent)?,
            None => &[],
        };
        let delivery = if outcome.is_some() {
            Delivery::Everyone
        } else {
            self.delivery(engine, &at)
        };
        let mut served = Served {
            unsent: self
                .served
                .as_ref()
                .map_or(at.next_event, |served| served.unsent),
            at,
            delivery,
            asked: None,
            outcome,
        };
        let mut views = None;
        if delivery == Delivery::Everyone {
            served.unsent = served.at.next_event;
            views = Some(self.show_everyone(engine, unsent, first)?);
        }
        let step_views = self.views(engine, delivery, views);
        self.prompt = if served.outcome.is_some() {
            None
        } else {
            self.build_prompt(engine)
        };
        if self.prompt.is_none() && served.outcome.is_none() {
            *self = before;
            return Err(TableError::NoPrompt(waiting_for(engine).to_owned()));
        }
        served.asked = self.prompt().map(|prompt| prompt.controller_seat);
        let step = self.step(step_views, &served);
        self.served = Some(served);
        Ok(step)
    }

    /// Turns a seat's answer to the open prompt into one engine command, and
    /// changes nothing. See the [module](self#one-answer-one-command).
    ///
    /// # Errors
    /// Rejects an answer of another seat, to another prompt, of another kind
    /// than the prompt asks, or with choices it does not have. Also rejects
    /// every answer when the engine has moved since the last observation.
    pub fn decode(
        &self,
        engine: &MagicEngine,
        seat: SeatId,
        answer: &DecisionAnswer,
    ) -> Result<TableCommand, TableRejection> {
        let mapping = self.open_mapping(engine)?;
        let prompt = &mapping.prompt;
        if prompt.controller_seat != seat {
            return Err(self.reject(
                RejectionReasonCode::UnauthorizedSeat,
                format!(
                    "expected seat {}, got seat {}",
                    prompt.controller_seat.0, seat.0
                ),
            ));
        }
        let (interaction_id, command) = match answer {
            DecisionAnswer::Concede => return self.concede(engine, seat),
            DecisionAnswer::Cancel { interaction_id } => (
                interaction_id,
                mapping.cancel_command.clone().ok_or_else(|| {
                    Refusal::new(
                        RejectionReasonCode::NotCancelable,
                        "prompt is not cancelable",
                    )
                }),
            ),
            DecisionAnswer::Submit {
                interaction_id,
                payload,
            } => (interaction_id, command_for(&mapping.kind, payload)),
        };
        if *interaction_id != prompt.interaction_id {
            return Err(self.reject(
                RejectionReasonCode::StaleInteractionId,
                format!(
                    "expected '{}', got '{}'",
                    prompt.interaction_id.0, interaction_id.0
                ),
            ));
        }
        let command = command.map_err(|refusal| self.reject(refusal.code, refusal.detail))?;
        let command_id = engine.pending_command_id().unwrap_or_else(|| {
            let answer = serde_json::to_vec(answer).unwrap_or_default();
            self.command_id(seat, &answer)
        });
        Ok(TableCommand {
            meta: self.meta(engine, command_id, mapping.subject, mapping.authority),
            command,
        })
    }

    /// The command with which a seat leaves the game, whoever has the prompt.
    /// Use it for a forfeit too. It changes nothing by itself.
    ///
    /// In a game of more than two the engine can refuse it for as long as
    /// another player's choice is open. Ask again after that answer.
    ///
    /// # Errors
    /// Rejects a seat that is not at the table, and any seat when the game is
    /// over or the engine has moved since the last observation.
    pub fn concede(
        &self,
        engine: &MagicEngine,
        seat: SeatId,
    ) -> Result<TableCommand, TableRejection> {
        self.check_current(engine)?;
        if seat.0 >= self.seats {
            return Err(self.reject(
                RejectionReasonCode::UnauthorizedSeat,
                format!("there is no seat {}", seat.0),
            ));
        }
        let player = seat_to_player(seat);
        Ok(TableCommand {
            meta: self.meta(engine, self.command_id(seat, b"concede"), player, player),
            command: MagicCommand::Concede,
        })
    }

    /// The reply to the seat when the engine refused its command, and `None`
    /// when it took the command.
    #[must_use]
    pub fn refusal(&self, outcome: &MagicOutcome) -> Option<TableRejection> {
        let code = match outcome {
            MagicOutcome::Rejected(rejection) => rejection.code(),
            MagicOutcome::Faulted(fault) => fault.code(),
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
            | MagicOutcome::SuspendedPayment(_) => return None,
        };
        Some(self.reject(
            RejectionReasonCode::ConstraintUnsatisfied,
            format!("the engine refused the answer: {code}"),
        ))
    }

    fn reject(&self, reason_code: RejectionReasonCode, detail: String) -> TableRejection {
        let (decision_seq, interaction_id) = self.prompt().map_or_else(
            || (self.decision_seq, InteractionId("none".to_owned())),
            |prompt| (prompt.decision_seq, prompt.interaction_id.clone()),
        );
        TableRejection {
            decision_seq,
            interaction_id,
            reason_code,
            detail,
        }
    }

    fn check_engine(&self, engine: &MagicEngine) -> Result<(), TableError> {
        if engine.match_id() != self.match_id {
            return Err(TableError::WrongMatch {
                expected: self.match_id,
                actual: engine.match_id(),
            });
        }
        if engine.pending_work_meta().is_some() {
            return Err(TableError::CommandUnfinished);
        }
        match &self.served {
            Some(served) => served.at.check_reached_by(engine),
            None => Ok(()),
        }
    }

    /// Checks that an answer given now is to what the last observation showed.
    fn check_current(&self, engine: &MagicEngine) -> Result<(), TableRejection> {
        let stale = |detail: &str| {
            Err(self.reject(RejectionReasonCode::StaleInteractionId, detail.to_owned()))
        };
        if self.finished() {
            return stale("game is already finished");
        }
        let current = engine.match_id() == self.match_id
            && self
                .served
                .as_ref()
                .is_some_and(|served| served.at == Position::of(engine));
        if current {
            Ok(())
        } else {
            stale("the game has moved on")
        }
    }

    fn open_mapping(&self, engine: &MagicEngine) -> Result<&ActivePromptMapping, TableRejection> {
        self.check_current(engine)?;
        self.prompt.as_ref().ok_or_else(|| {
            self.reject(
                RejectionReasonCode::StaleInteractionId,
                "no active prompt".to_owned(),
            )
        })
    }

    fn meta(
        &self,
        engine: &MagicEngine,
        command_id: ClientCommandId,
        subject: PlayerId,
        authority: PlayerId,
    ) -> MagicCommandMeta {
        MagicCommandMeta {
            match_id: self.match_id,
            command_id,
            actor: ActorId(u64::from(authority.0)),
            player: subject,
            base_revision: engine.state().revision,
            origin: CommandOrigin::Player,
        }
    }

    /// The ID of a command that answers the open prompt. It has 53 bits, which
    /// every JSON reader keeps exact.
    fn command_id(&self, seat: SeatId, answer: &[u8]) -> ClientCommandId {
        let mut hasher = CanonicalHasher::new(b"vizier-table/command/v1");
        hasher.u64(self.decision_seq);
        hasher.u32(u32::from(seat.0));
        hasher.bytes(answer);
        let digest = hasher.finish().0;
        let first = digest.first_chunk::<8>().copied().unwrap_or_default();
        ClientCommandId((u64::from_le_bytes(first) >> 11).max(1))
    }

    /// Decides who may see a position that the engine has newly reached.
    fn delivery(&self, engine: &MagicEngine, at: &Position) -> Delivery {
        let Some(served) = &self.served else {
            return Delivery::Everyone;
        };
        let Some(seat) = served.asked else {
            return Delivery::Everyone;
        };
        let left = engine
            .batches()
            .iter()
            .rev()
            .take_while(|batch| batch.first_event.0 >= served.at.next_event)
            .flat_map(|batch| &batch.events)
            .any(|event| matches!(event.kind, MagicEventKind::ParticipationChanged { .. }));
        if left {
            return Delivery::Everyone;
        }
        if is_in_flight_announcement(engine, seat) {
            return Delivery::Announcing {
                seat,
                number: self.decision_seq.saturating_add(1),
            };
        }
        let gave_up = served.at.command.is_some()
            && at.command != served.at.command
            && at.next_event == served.at.next_event;
        // Whoever is asked next must be told, also when that is not the seat
        // that gave its announcement up.
        if gave_up && self.next_asked(engine) == Some(seat) {
            Delivery::Withdrawn { seat }
        } else {
            Delivery::Everyone
        }
    }

    /// The seat that the next prompt is for, without opening it.
    fn next_asked(&self, engine: &MagicEngine) -> Option<SeatId> {
        let (mut streams, mut number) = (self.streams.clone(), self.decision_seq);
        build_active_prompt(engine, self.seats, &mut streams, &mut number)
            .map(|next| next.prompt.controller_seat)
    }

    fn show_everyone(
        &mut self,
        engine: &MagicEngine,
        batches: &[CommittedBatch],
        first: bool,
    ) -> Result<Vec<(StreamCursor, Vec<RedactedEvent>)>, TableError> {
        let mut shown = Vec::with_capacity(self.streams.len());
        let mut sent = Vec::with_capacity(self.streams.len());
        let mut streams = self.streams.clone();
        for stream in &mut streams {
            let events = project_batches(engine, batches, stream);
            shown.push(project_observation(engine, stream, None));
            let cursor = stream
                .advance_cursor(&events, first)
                .map_err(|error| TableError::Malformed(error.to_string()))?;
            sent.push((cursor, events));
        }
        self.streams = streams;
        self.shown = shown;
        Ok(sent)
    }

    /// The bundle of every stream in order. Without new events `sent` is
    /// `None`; a seat that alone may see the engine then sees it as it is.
    fn views(
        &mut self,
        engine: &MagicEngine,
        delivery: Delivery,
        sent: Option<Vec<(StreamCursor, Vec<RedactedEvent>)>>,
    ) -> Vec<ViewerProjectionBundle> {
        let announcement = match delivery {
            Delivery::Announcing { number, .. } => Some(InFlightAnnouncement {
                announcement_id: format!("vz-ann-{number}"),
                source_handle: None,
                card: None,
                cast_method: Some(CastMethodTag::Normal),
            }),
            Delivery::Everyone | Delivery::Withdrawn { .. } => None,
        };
        let sent = sent.unwrap_or_else(|| {
            let quiet = |stream: &ViewerStreamState| (stream.current_cursor(), Vec::new());
            self.streams.iter().map(quiet).collect()
        });
        let only = delivery.only_seat();
        self.streams
            .iter_mut()
            .zip(&self.shown)
            .zip(sent)
            .map(|((stream, shown), (cursor, events))| {
                let observation = if only.is_some() && stream.viewer() == only {
                    project_observation(engine, stream, announcement.clone())
                } else {
                    shown.clone()
                };
                ViewerProjectionBundle {
                    cursor,
                    events,
                    observation,
                }
            })
            .collect()
    }

    fn build_prompt(&mut self, engine: &MagicEngine) -> Option<ActivePromptMapping> {
        build_active_prompt(
            engine,
            self.seats,
            &mut self.streams,
            &mut self.decision_seq,
        )
    }

    fn step(&self, views: Vec<ViewerProjectionBundle>, served: &Served) -> TableStep {
        let mut views = views.into_iter();
        let seat_views: BTreeMap<_, _> = (0..self.seats).map(SeatId).zip(&mut views).collect();
        let only = served.delivery.only_seat();
        let (winners, reason) = match &served.outcome {
            Some(outcome) => (outcome.winners.clone(), Some(outcome.reason)),
            None => (Vec::new(), None),
        };
        TableStep {
            public_view: views.next().map(Box::new),
            silent_seats: seat_views
                .keys()
                .copied()
                .filter(|&seat| only.is_some_and(|only| only != seat))
                .collect(),
            seat_views,
            prompts: self.prompt().cloned().into_iter().collect(),
            finished: served.outcome.is_some(),
            winners,
            terminal_reason: reason,
        }
    }
}

/// The retained batches from the event `next` on.
fn batches_from(engine: &MagicEngine, next: u64) -> Result<&[CommittedBatch], TableError> {
    let batches = engine.batches();
    let start = batches.partition_point(|batch| batch.first_event.0 < next);
    let rest = &batches[start..];
    let held = match rest.first() {
        Some(batch) => batch.first_event.0 == next,
        None => engine.state().next_event.0 == next,
    };
    if held {
        Ok(rest)
    } else {
        Err(TableError::EventsNotRetained { next })
    }
}

fn in_game(engine: &MagicEngine, seat: SeatId) -> bool {
    engine
        .state()
        .active_instance()
        .players
        .get(&seat_to_player(seat))
        .is_some_and(|player| matches!(player.participation, PlayerParticipation::Playing))
}

/// What holds the engine up, without anything that a player may not know.
fn waiting_for(engine: &MagicEngine) -> &'static str {
    engine
        .open_decision()
        .map_or("an action", |open| DecisionKind::of(&open).words())
}

/// How the game ended, if it did. Every player sees the same end.
fn outcome(engine: &MagicEngine) -> Option<Outcome> {
    let view = engine.project_with(&mut ViewerProjection::new(PlayerId(1), 1));
    let terminal = view.terminal?;
    let winners: Vec<SeatId> = terminal.winners.into_iter().map(player_to_seat).collect();
    let reason = if winners.is_empty() {
        TerminalReason::Draw
    } else if terminal.reason == EndReason::Concession {
        TerminalReason::Conceded
    } else {
        TerminalReason::RulesOutcome
    };
    Some(Outcome { winners, reason })
}
