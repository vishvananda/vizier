#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! A guest bot for one seat: a value that takes a message and may return a
//! reply.
//!
//! [`TableBot::on_message`] is all there is to it. The bot has no thread,
//! file, socket or clock of its own. What it draws at random follows from
//! [`BotOptions::seed`], the game's own seed and the number of the decision,
//! so the same messages always get the same replies. Only a caller that sets
//! [`BotOptions::time`] lets the clock decide where a search ends.
//!
//! A bot that is lost can be replaced in the middle of a game: give the new
//! one the `game_start` message and then the open `choose` with its
//! observation. It has only forgotten which cards it saw go to a hand and
//! which offers it had tried.

use magic_table_proto::{
    BotCapabilities, BotTier, ClientToServerMessage, ClockSnapshot, DecisionAnswer, DecisionPrompt,
    ManaMode, PROTOCOL_MINOR, PROTOCOL_VERSION, PromptSpec, RedactedEvent, RejectionReasonCode,
    SeatObservation, ServerToClientMessage, StreamCursor,
};
use vizier_magic::CardPack;
use vizier_magic::bot_search::Deadline;

use crate::handles::splitmix64;
use crate::heuristic::HeuristicBot;
use knowledge::{Delivery, Knowledge};
use search::{BeliefSearch, Question};

mod knowledge;
mod search;

/// How a bot decides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BotMode {
    /// Monte Carlo tree search over worlds that fit what the seat knows.
    #[default]
    Mcts,
    /// Minimax over such worlds.
    Minimax,
    /// A [`HeuristicBot`] only. The other modes use it for the decisions that
    /// they cannot search.
    Heuristic,
}

/// A limit on the time of a decision, by a clock of the caller.
#[derive(Clone, Copy, Debug)]
pub struct TimeLimit {
    /// Milliseconds from any fixed point.
    pub now_ms: fn() -> u64,
    /// The longest search. The bot takes less when its seat's clock is low.
    pub decision_ms: u64,
}

/// How a bot plays.
#[derive(Clone, Debug)]
pub struct BotOptions {
    /// The name that the bot gives in its `hello`.
    pub name: String,
    pub mode: BotMode,
    /// The most search nodes for a decision. The rules work is bounded in
    /// proportion, so this bounds a decision also without a clock.
    pub max_nodes: u64,
    /// How many worlds a search looks at, from 1 to 8.
    pub worlds: usize,
    pub max_depth: u16,
    pub seed: u64,
    /// `None` leaves the work limits alone in charge.
    pub time: Option<TimeLimit>,
}

impl Default for BotOptions {
    fn default() -> Self {
        Self {
            name: "vizier-bot".to_owned(),
            mode: BotMode::Mcts,
            max_nodes: 250,
            worlds: 2,
            max_depth: 4,
            seed: 0x5649_5a49_4552_0001,
            time: None,
        }
    }
}

/// Why a bot cannot go on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotError {
    /// The events up to `seq` do not chain to the ones before.
    BrokenStream { seq: u64 },
    /// The server speaks another protocol.
    OtherProtocol(String),
    /// The server refused the bot.
    Refused {
        reason_code: RejectionReasonCode,
        detail: String,
    },
}

impl std::fmt::Display for BotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BrokenStream { seq } => write!(f, "the event stream breaks at {seq}"),
            Self::OtherProtocol(protocol) => write!(f, "the server speaks {protocol}"),
            Self::Refused {
                reason_code,
                detail,
            } => write!(f, "the server refused: {detail} ({reason_code:?})"),
        }
    }
}

impl std::error::Error for BotError {}

/// A guest bot. See the [module](self) for its use.
pub struct TableBot {
    options: BotOptions,
    search: Option<BeliefSearch>,
    heuristic: HeuristicBot,
    game_seed: u64,
    knowledge: Knowledge,
    /// What the seat sees now, if its last message told.
    view: Option<SeatObservation>,
    /// What happened since the last decision.
    news: Vec<RedactedEvent>,
    last_answer: Option<DecisionAnswer>,
}

impl TableBot {
    /// A bot that looks its cards up in `pack`, which may hold the cards of
    /// one match only: it asks for no other than those that its messages
    /// name. Without a pack it is a heuristic bot.
    #[must_use]
    pub fn new(options: BotOptions, pack: Option<CardPack>) -> Self {
        let search = match options.mode {
            BotMode::Mcts | BotMode::Minimax => pack.map(BeliefSearch::new),
            BotMode::Heuristic => None,
        };
        Self {
            heuristic: HeuristicBot::new(options.seed),
            options,
            search,
            game_seed: 0,
            knowledge: Knowledge::default(),
            view: None,
            news: Vec::new(),
            last_answer: None,
        }
    }

    /// The message with which the bot introduces itself.
    #[must_use]
    pub fn hello(&self) -> ClientToServerMessage {
        ClientToServerMessage::Hello {
            protocol: PROTOCOL_VERSION.to_owned(),
            minor: PROTOCOL_MINOR,
            capabilities: BotCapabilities {
                bot_name: self.options.name.clone(),
                engine_family: "vizier".to_owned(),
                bot_tier: if self.search.is_some() {
                    BotTier::Tier1SnapshotSearch
                } else {
                    BotTier::Tier0RedactedPolicy
                },
                requires_open_decklist: false,
                max_seats: 8,
                preferred_mana_mode: ManaMode::EngineAutopay,
            },
        }
    }

    /// Where the bot's event stream stands, for `resume_table`.
    #[must_use]
    pub const fn cursor(&self) -> Option<&StreamCursor> {
        self.knowledge.cursor()
    }

    /// Takes one message in and gives the reply, if the message wants one.
    ///
    /// A `choose` or `action_rejected` gets an `answer`. An update after a
    /// gap in the events gets a `request_resync` when it has no observation
    /// to go on from.
    ///
    /// # Errors
    /// Fails when the events do not chain, or when the server refuses the bot
    /// or speaks another protocol.
    pub fn on_message(
        &mut self,
        message: &ServerToClientMessage,
    ) -> Result<Option<ClientToServerMessage>, BotError> {
        match message {
            ServerToClientMessage::HelloAck { protocol, .. } => {
                if protocol != PROTOCOL_VERSION {
                    return Err(BotError::OtherProtocol(protocol.clone()));
                }
                Ok(None)
            }
            ServerToClientMessage::GameStart {
                seat,
                bot_seed,
                own_deck,
                other_decks,
                ..
            } => {
                self.game_seed = *bot_seed;
                self.knowledge = Knowledge::for_game(seat.zip(own_deck.as_ref()), other_decks);
                self.heuristic = HeuristicBot::new(splitmix64(self.options.seed ^ bot_seed));
                self.view = None;
                self.news.clear();
                self.last_answer = None;
                if let Some(search) = &mut self.search {
                    search.start_game();
                }
                Ok(None)
            }
            ServerToClientMessage::Choose {
                game_id,
                clock,
                cursor,
                events,
                observation,
                prompt,
            } => {
                if self.receive(cursor, events, observation.as_deref())? == Delivery::Gap {
                    return Ok(Some(resync(game_id)));
                }
                let answer = self.choose(*clock, prompt);
                Ok(Some(self.reply(game_id, answer)))
            }
            ServerToClientMessage::ObserveUpdate {
                game_id,
                cursor,
                events,
                observation,
            } => {
                let delivery = self.receive(cursor, events, observation.as_deref())?;
                Ok((delivery == Delivery::Gap).then(|| resync(game_id)))
            }
            ServerToClientMessage::ActionRejected {
                game_id, prompt, ..
            } => {
                if let Some(answer) = &self.last_answer {
                    self.heuristic.rejected(prompt, answer);
                }
                if let Some(search) = &mut self.search {
                    search.clear_plan();
                }
                let seat = prompt.controller_seat;
                let answer = self.heuristic.choose(seat, self.view.as_ref(), &[], prompt);
                Ok(Some(self.reply(game_id, answer)))
            }
            ServerToClientMessage::GameOver { cursor, events, .. } => {
                self.receive(cursor, events, None)?;
                Ok(None)
            }
            ServerToClientMessage::ProtocolError {
                reason_code,
                detail,
            } => Err(BotError::Refused {
                reason_code: *reason_code,
                detail: detail.clone(),
            }),
            ServerToClientMessage::TableJoined { .. } | ServerToClientMessage::Pong { .. } => {
                Ok(None)
            }
        }
    }

    fn receive(
        &mut self,
        cursor: &StreamCursor,
        events: &[RedactedEvent],
        observation: Option<&SeatObservation>,
    ) -> Result<Delivery, BotError> {
        let delivery = self.knowledge.receive(cursor, events, observation)?;
        if observation.is_some() || !events.is_empty() {
            self.view = observation.cloned();
        }
        self.news.extend_from_slice(events);
        Ok(delivery)
    }

    /// Asks the search, and the rules of thumb where it has no answer.
    fn choose(&mut self, clock: ClockSnapshot, prompt: &DecisionPrompt) -> DecisionAnswer {
        let view = self.view.as_ref();
        let (search, options) = (self.search.as_mut(), &self.options);
        let question = view.map(|observation| Question {
            observation,
            prompt,
            knowledge: &self.knowledge,
            seed: splitmix64(splitmix64(options.seed ^ self.game_seed) ^ prompt.decision_seq),
            deadline: options.time.map(|limit| deadline(limit, clock)),
        });
        let plan = |blocked: &_| {
            let search = search?;
            if let PromptSpec::SelectTargets { slots, .. } = &prompt.spec
                && let Some(targets) = search.take_planned_targets(view, slots)
            {
                return Some(targets);
            }
            search.choose(question?, options, blocked)
        };
        let seat = prompt.controller_seat;
        let answer = self
            .heuristic
            .choose_with(seat, view, &self.news, prompt, plan);
        self.news.clear();
        answer
    }

    fn reply(&mut self, game_id: &str, answer: DecisionAnswer) -> ClientToServerMessage {
        if matches!(answer, DecisionAnswer::Cancel { .. })
            && let Some(search) = &mut self.search
        {
            search.clear_plan();
        }
        self.last_answer = Some(answer.clone());
        ClientToServerMessage::Answer {
            game_id: game_id.to_owned(),
            answer,
        }
    }
}

fn resync(game_id: &str) -> ClientToServerMessage {
    ClientToServerMessage::RequestResync {
        game_id: game_id.to_owned(),
    }
}

/// Stops a search well before the seat runs out of time.
fn deadline(limit: TimeLimit, clock: ClockSnapshot) -> Deadline {
    let time = limit
        .decision_ms
        .min(clock.max_decision_ms / 2)
        .min(clock.remaining_bank_ms / 10)
        .max(20);
    Deadline {
        now_ms: limit.now_ms,
        end_ms: (limit.now_ms)().saturating_add(time),
    }
}
