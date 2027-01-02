#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! A bot that plays a seat by rules of thumb.
//!
//! [`HeuristicBot`] is a value: it is given what its seat sees and is asked,
//! and returns the answer. It needs no engine, no card pack and no clock, and
//! the same inputs always get the same answer. What it remembers is small and
//! can be saved with serde between any two calls.
//!
//! # It comes to an end
//!
//! An offer that led to nothing is not taken again before something happens,
//! and only [`MAX_FAILURES`] times in a turn. An activated ability is used at
//! most [`MAX_ACTIVATIONS`] times in a turn. After [`MAX_OFFERS`] offers of
//! any kind the bot only passes and declines until the next turn. An answer
//! that the host rejected is not given to the same prompt again as long as
//! the bot knows another.

use std::collections::{BTreeMap, BTreeSet};

use magic_table_proto::{
    ActionCode, ActionOption, AnswerSpec, ChoiceId, DecisionAnswer, DecisionPrompt,
    DecisionPurpose, InteractionId, PromptSpec, RedactedEvent, SeatId, SeatObservation,
};
use serde::{Deserialize, Serialize};

mod legal;
mod policy;

/// How often one offer may fail in a turn before the bot leaves it alone.
pub const MAX_FAILURES: u8 = 3;
/// How often the bot uses one ability of one object in a turn.
pub const MAX_ACTIVATIONS: u8 = 2;
/// How many offers the bot takes in a turn, whatever they are.
pub const MAX_OFFERS: u16 = 60;
/// How many other answers the bot tries when a prompt's host rejects them.
const MAX_ALTERNATIVES: usize = 24;

/// A bot for one seat. See the [module](self) for its use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeuristicBot {
    /// Decides between offers that the bot likes the same.
    seed: u64,
    turn: u32,
    /// The offers taken this turn, by [`offer_key`].
    offers: BTreeMap<u64, Tally>,
    offers_taken: u16,
    /// Offers that led to nothing since the last event.
    dead_ends: BTreeSet<u64>,
    last_offer: Option<u64>,
    /// The first answer since the bot last had priority that it could have
    /// given otherwise, by [`choice_key`] or [`offer_key`].
    #[serde(default)]
    last_choice: Option<u64>,
    /// The prompt that `rejected` belongs to.
    prompt: Option<InteractionId>,
    /// Digests of the answers that the host rejected under that prompt.
    rejected: BTreeSet<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Tally {
    taken: u8,
    failed: u8,
}

impl HeuristicBot {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            seed,
            turn: 0,
            offers: BTreeMap::new(),
            offers_taken: 0,
            dead_ends: BTreeSet::new(),
            last_offer: None,
            last_choice: None,
            prompt: None,
            rejected: BTreeSet::new(),
        }
    }

    /// Answers the open prompt of `seat`.
    ///
    /// `observation` is the seat's own view, and `events` are the seat's
    /// events since the last call. Without an observation the bot answers
    /// from the prompt alone.
    ///
    /// The answer always has the form that the prompt asks for. The host can
    /// still reject it, for a rule that the prompt does not tell. Then call
    /// [`HeuristicBot::rejected`], and this again with the same prompt.
    #[must_use]
    pub fn choose(
        &mut self,
        seat: SeatId,
        observation: Option<&SeatObservation>,
        events: &[RedactedEvent],
        prompt: &DecisionPrompt,
    ) -> DecisionAnswer {
        self.choose_with(seat, observation, events, prompt, |_| None)
    }

    /// Learns that the host rejected `answer` to `prompt`.
    pub fn rejected(&mut self, prompt: &DecisionPrompt, answer: &DecisionAnswer) {
        self.open(prompt);
        self.rejected.insert(answer_digest(answer));
        if let DecisionAnswer::Submit {
            payload: AnswerSpec::Choose { choice_id },
            ..
        } = answer
            && let Some(option) = option_of(prompt, choice_id)
        {
            self.fail(offer_key(option));
        }
    }

    /// [`HeuristicBot::choose`] with a planner that is asked before the rules
    /// of thumb. It gets the choices that are not to be taken now.
    pub(crate) fn choose_with(
        &mut self,
        seat: SeatId,
        observation: Option<&SeatObservation>,
        events: &[RedactedEvent],
        prompt: &DecisionPrompt,
        plan: impl FnOnce(&BTreeSet<ChoiceId>) -> Option<AnswerSpec>,
    ) -> DecisionAnswer {
        self.note_time(observation, events);
        self.open(prompt);
        if prompt.purpose == DecisionPurpose::Priority {
            self.last_offer = None;
            self.last_choice = None;
        }
        let answer = self.first_acceptable(seat, observation, prompt, plan);
        match &answer {
            DecisionAnswer::Submit {
                payload: AnswerSpec::Choose { choice_id },
                ..
            } => {
                if let Some(option) = option_of(prompt, choice_id) {
                    self.take(prompt, option);
                }
            }
            DecisionAnswer::Cancel { .. } => {
                // What is announced when an ability resolves came from a
                // choice then. To cancel it takes the game back to before the
                // ability resolved, and the same choice comes again.
                let choice = self.last_choice.take();
                if let Some(led_here) = self.last_offer.take().or(choice) {
                    self.fail(led_here);
                }
            }
            DecisionAnswer::Submit {
                payload: AnswerSpec::Objects { .. },
                ..
            } if prompt.can_cancel => {
                self.last_choice.get_or_insert(choice_key(prompt));
            }
            DecisionAnswer::Submit { .. } | DecisionAnswer::Concede => {}
        }
        answer
    }

    fn first_acceptable(
        &self,
        seat: SeatId,
        observation: Option<&SeatObservation>,
        prompt: &DecisionPrompt,
        plan: impl FnOnce(&BTreeSet<ChoiceId>) -> Option<AnswerSpec>,
    ) -> DecisionAnswer {
        let submit = |payload| DecisionAnswer::Submit {
            interaction_id: prompt.interaction_id.clone(),
            payload,
        };
        let cancel = || {
            prompt.can_cancel.then(|| DecisionAnswer::Cancel {
                interaction_id: prompt.interaction_id.clone(),
            })
        };
        let open = |answer: &DecisionAnswer| !self.rejected.contains(&answer_digest(answer));
        let legal = |shift| submit(legal::answer(prompt, observation, shift));

        let led_nowhere = matches!(prompt.spec, PromptSpec::SelectObjects { .. })
            && self.is_dead_end(choice_key(prompt));
        if (prompt.cancel_only || led_nowhere || is_hopeless(prompt))
            && let Some(cancel) = cancel().filter(open)
        {
            return cancel;
        }
        let blocked = self.blocked(prompt);
        if let Some(planned) = plan(&blocked).map(submit).filter(open) {
            return planned;
        }
        let view = policy::View {
            seat,
            observation,
            seed: self.seed,
            tired: self.offers_taken >= MAX_OFFERS,
            taken: self.offers_taken,
        };
        // A prompt can offer modes that turn out to have no target. Others may
        // have one, so the bot tries them once before it gives up.
        let other_modes = matches!(prompt.spec, PromptSpec::SelectModes { .. }).then(|| legal(0));
        policy::answer(&view, prompt, &blocked)
            .map_or_else(|| Some(legal(0)), |payload| Some(submit(payload)))
            .into_iter()
            .chain(other_modes)
            .chain(cancel())
            .chain((0..MAX_ALTERNATIVES).map(legal))
            .find(open)
            .unwrap_or_else(|| legal(0))
    }

    /// Starts to count anew when the turn changes, and forgets the dead ends
    /// when anything happened.
    fn note_time(&mut self, observation: Option<&SeatObservation>, events: &[RedactedEvent]) {
        if !events.is_empty() {
            self.dead_ends.clear();
        }
        let began = events.iter().rev().find_map(|event| {
            if let RedactedEvent::TurnBegan { turn, .. } = event {
                Some(*turn)
            } else {
                None
            }
        });
        if let Some(turn) = observation.map(|observation| observation.turn).or(began)
            && turn != self.turn
        {
            self.turn = turn;
            self.offers.clear();
            self.offers_taken = 0;
            self.dead_ends.clear();
        }
    }

    fn open(&mut self, prompt: &DecisionPrompt) {
        if self.prompt.as_ref() != Some(&prompt.interaction_id) {
            self.prompt = Some(prompt.interaction_id.clone());
            self.rejected.clear();
        }
    }

    fn take(&mut self, prompt: &DecisionPrompt, option: &ActionOption) {
        if !policy::is_progress(option) {
            return;
        }
        self.offers_taken = self.offers_taken.saturating_add(1);
        if prompt.purpose == DecisionPurpose::Priority {
            let key = offer_key(option);
            let tally = self.offers.entry(key).or_default();
            tally.taken = tally.taken.saturating_add(1);
            self.last_offer = Some(key);
        } else if matches!(&prompt.spec, PromptSpec::SelectAction { options } if options.len() > 1)
        {
            self.last_choice.get_or_insert(offer_key(option));
        }
    }

    fn fail(&mut self, offer: u64) {
        let tally = self.offers.entry(offer).or_default();
        tally.failed = tally.failed.saturating_add(1);
        self.dead_ends.insert(offer);
        if self.last_offer == Some(offer) {
            self.last_offer = None;
        }
    }

    /// Whether the answer led to nothing since the last event, or too often in
    /// this turn.
    fn is_dead_end(&self, key: u64) -> bool {
        let failed = self.offers.get(&key).map_or(0, |tally| tally.failed);
        self.dead_ends.contains(&key) || failed >= MAX_FAILURES
    }

    /// The choices of a prompt that are not to be taken now.
    fn blocked(&self, prompt: &DecisionPrompt) -> BTreeSet<ChoiceId> {
        let PromptSpec::SelectAction { options } = &prompt.spec else {
            return BTreeSet::new();
        };
        let is_blocked = |option: &&ActionOption| {
            let key = offer_key(option);
            let tally = self.offers.get(&key).copied().unwrap_or_default();
            let ability = matches!(
                option.semantic.action,
                Some(ActionCode::ActivateAbility | ActionCode::KeywordBoardAction)
            );
            self.is_dead_end(key) || (ability && tally.taken >= MAX_ACTIVATIONS)
        };
        options
            .iter()
            .filter(is_blocked)
            .map(|option| option.choice_id.clone())
            .collect()
    }
}

fn option_of<'a>(prompt: &'a DecisionPrompt, choice: &ChoiceId) -> Option<&'a ActionOption> {
    match &prompt.spec {
        PromptSpec::SelectAction { options } => {
            options.iter().find(|option| option.choice_id == *choice)
        }
        PromptSpec::SelectModes { .. }
        | PromptSpec::ChooseNumber { .. }
        | PromptSpec::SelectTargets { .. }
        | PromptSpec::AssignAmounts { .. }
        | PromptSpec::PayMana { .. }
        | PromptSpec::SelectObjects { .. }
        | PromptSpec::ArrangeCards { .. }
        | PromptSpec::OrderObjects { .. }
        | PromptSpec::DeclareAttackers { .. }
        | PromptSpec::DeclareBlockers { .. }
        | PromptSpec::AssignCombatDamage { .. }
        | PromptSpec::ChooseValue { .. }
        | PromptSpec::MatchControl { .. } => None,
    }
}

/// Whether the prompt asks for mana that the seat does not have.
/// Whether an announcement is not worth to go on with: the seat cannot pay
/// its cost, or only for an X of zero.
fn is_hopeless(prompt: &DecisionPrompt) -> bool {
    match &prompt.spec {
        PromptSpec::PayMana {
            can_confirm_auto, ..
        } => !can_confirm_auto,
        PromptSpec::ChooseNumber { variables } => {
            !variables.is_empty() && variables.iter().all(|variable| variable.max <= 0)
        }
        PromptSpec::SelectAction { .. }
        | PromptSpec::SelectModes { .. }
        | PromptSpec::SelectTargets { .. }
        | PromptSpec::AssignAmounts { .. }
        | PromptSpec::SelectObjects { .. }
        | PromptSpec::ArrangeCards { .. }
        | PromptSpec::OrderObjects { .. }
        | PromptSpec::DeclareAttackers { .. }
        | PromptSpec::DeclareBlockers { .. }
        | PromptSpec::AssignCombatDamage { .. }
        | PromptSpec::ChooseValue { .. }
        | PromptSpec::MatchControl { .. } => false,
    }
}

/// Tells choices of objects apart by what they are for and what they offer.
fn choice_key(prompt: &DecisionPrompt) -> u64 {
    json_digest(&(&prompt.purpose, &prompt.spec))
}

/// Tells offers apart by what they do. The choice ID will not do: it is only
/// the place in the list of one prompt.
fn offer_key(option: &ActionOption) -> u64 {
    json_digest(&option.semantic)
}

fn answer_digest(answer: &DecisionAnswer) -> u64 {
    json_digest(answer)
}

/// FNV-1a over the JSON form.
fn json_digest(value: &impl Serialize) -> u64 {
    serde_json::to_vec(value)
        .unwrap_or_default()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}
