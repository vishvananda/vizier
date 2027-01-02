#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! `VizierBot`: `magic-table/v1` Guest Bot for Vizier supporting both local
//! stdio NDJSON and remote WebSocket play across 2..=8 seats.

use std::collections::BTreeMap;

use magic_table_botkit::DeckPosterior;
use magic_table_botkit::client::{BotHandler, ChooseContext, GameStartInfo, RejectedContext};
use magic_table_proto::{
    BotCapabilities, BotTier, DecisionAnswer, ManaMode, PromptSpec, SeatId, SeatObservation,
};

use crate::heuristic::HeuristicBot;
use crate::shadow::{VizierBotMode, VizierSearchOptions, VizierShadowSearch};

/// Configuration for [`VizierBot`].
#[derive(Clone, Debug)]
pub struct VizierBotConfig {
    /// Display name announced during `hello`.
    pub name: String,
    /// Search options (`Mcts` default, `Minimax`, or `Heuristic`).
    pub search: VizierSearchOptions,
}

impl VizierBotConfig {
    /// Creates a default native belief-MCTS configuration.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            search: VizierSearchOptions::default(),
        }
    }
}

/// A search over the decisions it can look ahead from, and a
/// [`HeuristicBot`] for all others.
pub struct VizierBot {
    config: VizierBotConfig,
    shadow: Option<VizierShadowSearch>,
    heuristic: HeuristicBot,
    posteriors: BTreeMap<SeatId, DeckPosterior>,
    /// What the seat was shown with the open prompt, for an answer after a
    /// rejection, which brings no view of its own.
    view: Option<SeatObservation>,
    last_answer: Option<DecisionAnswer>,
}

impl VizierBot {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self::with_config(VizierBotConfig::new(name))
    }

    #[must_use]
    pub fn with_config(config: VizierBotConfig) -> Self {
        let shadow = if config.search.mode == VizierBotMode::Heuristic {
            None
        } else {
            match VizierShadowSearch::new(config.search.clone()) {
                Ok(s) => Some(s),
                Err(err) => {
                    eprintln!(
                        "vizier-table-bot: falling back to heuristic (failed to init card pack: {err})"
                    );
                    None
                }
            }
        };
        Self {
            heuristic: HeuristicBot::new(config.search.seed),
            config,
            shadow,
            posteriors: BTreeMap::new(),
            view: None,
            last_answer: None,
        }
    }

    /// Forgets the plan when the answer takes an announcement back.
    fn remember(&mut self, answer: DecisionAnswer) -> DecisionAnswer {
        if matches!(answer, DecisionAnswer::Cancel { .. })
            && let Some(shadow) = &mut self.shadow
        {
            shadow.clear_plan();
        }
        self.last_answer = Some(answer.clone());
        answer
    }
}

impl BotHandler for VizierBot {
    fn capabilities(&self) -> BotCapabilities {
        let tier = if self.shadow.is_some() {
            BotTier::Tier1SnapshotSearch
        } else {
            BotTier::Tier0RedactedPolicy
        };
        BotCapabilities {
            bot_name: self.config.name.clone(),
            engine_family: "vizier".to_owned(),
            bot_tier: tier,
            requires_open_decklist: false,
            max_seats: 8,
            preferred_mana_mode: ManaMode::EngineAutopay,
        }
    }

    fn on_game_start(&mut self, info: &GameStartInfo) {
        self.heuristic = HeuristicBot::new(self.config.search.seed ^ info.bot_seed);
        self.view = None;
        self.last_answer = None;
        self.posteriors.clear();
        for (&seat, disclosed) in &info.other_decks {
            self.posteriors
                .insert(seat, DeckPosterior::from_disclosed(seat, disclosed, None));
        }
        if let Some(shadow) = &mut self.shadow {
            shadow.on_game_start(info);
        }
    }

    fn choose(&mut self, ctx: &ChooseContext<'_>) -> DecisionAnswer {
        let (shadow, posteriors) = (&mut self.shadow, &self.posteriors);
        let answer = self.heuristic.choose_with(
            ctx.prompt.controller_seat,
            ctx.observation,
            ctx.events,
            ctx.prompt,
            |blocked| {
                let shadow = shadow.as_mut()?;
                if let PromptSpec::SelectTargets { slots, .. } = &ctx.prompt.spec
                    && let Some(targets) = shadow.take_planned_targets(ctx.observation, slots)
                {
                    return Some(targets);
                }
                shadow.choose(ctx, posteriors, blocked)
            },
        );
        self.view = ctx.observation.cloned();
        self.remember(answer)
    }

    fn on_action_rejected(&mut self, ctx: &RejectedContext<'_>) -> DecisionAnswer {
        if let Some(shadow) = &mut self.shadow {
            shadow.clear_plan();
        }
        if let Some(answer) = &self.last_answer {
            self.heuristic.rejected(ctx.prompt, answer);
        }
        let answer = self.heuristic.choose(
            ctx.prompt.controller_seat,
            self.view.as_ref(),
            &[],
            ctx.prompt,
        );
        self.remember(answer)
    }
}
