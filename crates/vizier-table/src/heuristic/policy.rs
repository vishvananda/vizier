//! The rules of thumb: what a seat likes among legal answers.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use magic_table_proto::decision::{AttackPick, TargetRelationRule};
use magic_table_proto::{
    ActionCode, ActionOption, AnswerSpec, AttackTargetRef, AttackerConstraint, AttackerSpec,
    BlockerSpec, CardRef, ChoiceId, DecisionPrompt, DecisionPurpose, KeywordInstance, ManaAnswer,
    NumberVarSpec, ObjHandle, PermanentView, PhaseKind, PromptSpec, SeatId, SeatObservation,
    SelectionConstraint, TargetOption, TargetRef, TargetSlotSpec,
};

use super::{legal, offer_key};
use crate::handles::splitmix64;

/// How many offers the bot takes in a turn before it answers questions in
/// another way than the one that it likes best.
const SAME_ANSWERS: u16 = 24;

/// What the seat decides from.
pub(super) struct View<'a> {
    pub(super) seat: SeatId,
    pub(super) observation: Option<&'a SeatObservation>,
    pub(super) seed: u64,
    /// The bot has done enough this turn: it only passes and declines.
    pub(super) tired: bool,
    /// How many offers the bot has taken this turn.
    pub(super) taken: u16,
}

/// The answer that the seat likes best, or `None` for a prompt on which it
/// has no opinion.
pub(super) fn answer(
    view: &View<'_>,
    prompt: &DecisionPrompt,
    blocked: &BTreeSet<ChoiceId>,
) -> Option<AnswerSpec> {
    match &prompt.spec {
        PromptSpec::SelectAction { options } => view
            .action(&prompt.purpose, options, blocked)
            .map(|choice_id| AnswerSpec::Choose { choice_id }),
        PromptSpec::SelectTargets { slots, relations } => Some(view.targets(slots, relations)),
        PromptSpec::DeclareAttackers { attackers, .. } => Some(view.attackers(attackers)),
        PromptSpec::DeclareBlockers {
            blockers,
            attacker_constraints,
        } => Some(view.blockers(blockers, attacker_constraints)),
        PromptSpec::PayMana {
            can_confirm_auto, ..
        } => can_confirm_auto.then_some(AnswerSpec::Mana(ManaAnswer::ConfirmAuto)),
        PromptSpec::SelectObjects {
            candidates,
            constraint: SelectionConstraint::Count { max, .. },
            ..
        } if is_gain(&prompt.purpose) => Some(AnswerSpec::Objects {
            choice_ids: candidates
                .iter()
                .take(*max as usize)
                .map(|candidate| candidate.choice_id.clone())
                .collect(),
        }),
        PromptSpec::SelectModes {
            modes,
            min_total,
            max_total,
            budget,
        } => {
            // Modes that share a budget are all paid for. Any other mode can
            // cost more, which the prompt does not always tell.
            let wanted = if budget.is_some() {
                *max_total
            } else {
                (*min_total).max(1).min(*max_total)
            };
            let draw = splitmix64(view.seed ^ prompt.decision_seq) % 64;
            let first = usize::try_from(draw).unwrap_or(0);
            let picks = legal::modes_within(modes, wanted as usize, *budget, first);
            (picks.len() >= *min_total as usize).then_some(AnswerSpec::Modes { picks })
        }
        PromptSpec::ChooseNumber { variables } => Some(AnswerSpec::Numbers {
            values: variables
                .iter()
                .map(|variable| view.number(variable, prompt.can_cancel))
                .collect(),
        }),
        PromptSpec::AssignAmounts { .. }
        | PromptSpec::SelectObjects { .. }
        | PromptSpec::ArrangeCards { .. }
        | PromptSpec::OrderObjects { .. }
        | PromptSpec::AssignCombatDamage { .. }
        | PromptSpec::ChooseValue { .. }
        | PromptSpec::MatchControl { .. } => None,
    }
}

/// Whether the selected objects are to the seat's good, so that more of them
/// is better. Anything else is a cost or a loss, or not known to be a gain.
fn is_gain(purpose: &DecisionPurpose) -> bool {
    *purpose == DecisionPurpose::SearchLibrary
        || [
            "put_permanent_from_hand",
            "miracle_reveal",
            "commander_return",
        ]
        .iter()
        .any(|gain| matches!(purpose, DecisionPurpose::Other { tag } if tag == gain))
}

/// Whether the offer does something, in contrast to a pass or a refusal.
pub(super) const fn is_progress(option: &ActionOption) -> bool {
    match option.semantic.action {
        Some(
            ActionCode::PlayLand
            | ActionCode::CastSpell
            | ActionCode::ActivateAbility
            | ActionCode::ActivateManaAbility
            | ActionCode::TakeSpecialAction
            | ActionCode::KeywordBoardAction
            | ActionCode::Accept
            | ActionCode::PlayFirst
            | ActionCode::ApplyReplacement,
        ) => true,
        Some(ActionCode::PassPriority | ActionCode::Decline | ActionCode::DrawFirst) => false,
        None => matches!(option.semantic.boolean_value, Some(true)),
    }
}

impl View<'_> {
    fn action(
        &self,
        purpose: &DecisionPurpose,
        options: &[ActionOption],
        blocked: &BTreeSet<ChoiceId>,
    ) -> Option<ChoiceId> {
        let keeps = |option: &&ActionOption| is_progress(option) == self.keeps_hand();
        if *purpose == DecisionPurpose::MulliganKeepOrToss
            && let Some(option) = options.iter().find(keeps)
            && !blocked.contains(&option.choice_id)
        {
            return Some(option.choice_id.clone());
        }
        // Two permanents can set each other off for as long as nobody answers
        // a question in another way. In a long turn each answer has its time.
        let round = usize::from(self.taken / SAME_ANSWERS);
        if *purpose == DecisionPurpose::ChooseValue && round > 0 {
            return options
                .get(round % options.len().max(1))
                .filter(|option| !blocked.contains(&option.choice_id))
                .map(|option| option.choice_id.clone());
        }
        options
            .iter()
            .filter(|option| !blocked.contains(&option.choice_id))
            .filter(|option| !(self.tired && is_progress(option)))
            .max_by_key(|option| {
                let draw = splitmix64(self.seed ^ offer_key(option));
                (self.score(option), draw)
            })
            .map(|option| option.choice_id.clone())
    }

    fn score(&self, option: &ActionOption) -> i32 {
        match option.semantic.action {
            Some(ActionCode::PlayLand) => 130,
            Some(ActionCode::CastSpell) if self.in_own_main_phase() => 112,
            Some(ActionCode::CastSpell) => 85,
            Some(ActionCode::TakeSpecialAction) => 68,
            Some(ActionCode::ActivateAbility | ActionCode::KeywordBoardAction) => 62,
            Some(ActionCode::Accept | ActionCode::PlayFirst | ActionCode::ApplyReplacement) => 50,
            None => 5,
            Some(ActionCode::PassPriority) => 0,
            Some(ActionCode::Decline | ActionCode::DrawFirst) => -5,
            // Payments tap what they need.
            Some(ActionCode::ActivateManaAbility) => -20,
        }
    }

    fn in_own_main_phase(&self) -> bool {
        self.observation.is_some_and(|observation| {
            observation.active_seat == self.seat
                && matches!(
                    observation.phase,
                    PhaseKind::PrecombatMain | PhaseKind::PostcombatMain
                )
        })
    }

    /// Two to five basic lands are enough, and five cards are few enough.
    fn keeps_hand(&self) -> bool {
        let hand = self
            .observation
            .and_then(|observation| {
                let own = |player: &&magic_table_proto::PlayerView| player.seat == self.seat;
                observation.players.iter().find(own)
            })
            .and_then(|player| player.hand.as_ref());
        hand.is_none_or(|hand| {
            let lands = hand
                .iter()
                .filter(|card| card.card.as_ref().is_some_and(is_basic_land))
                .count();
            hand.len() <= 5 || (2..=5).contains(&lands)
        })
    }

    fn permanent(&self, handle: ObjHandle) -> Option<&PermanentView> {
        self.observation?
            .players
            .iter()
            .flat_map(|player| &player.battlefield)
            .find(|permanent| permanent.handle == handle)
    }

    fn life(&self, seat: SeatId) -> i32 {
        self.observation
            .and_then(|observation| observation.players.iter().find(|p| p.seat == seat))
            .map_or(20, |player| player.life)
    }

    /// As much as the seat can pay for a spell or ability that it announces,
    /// but not with its life, and otherwise as little as it must. A suggested
    /// value can mean that not all the values between the limits are legal.
    fn number(&self, variable: &NumberVarSpec, announces: bool) -> i32 {
        let most = variable.max.max(variable.min);
        let value = match variable.suggested {
            Some(value) => value,
            None if !announces => variable.min,
            None if most < self.life(self.seat) => most,
            None => (self.life(self.seat) - 1) / 2,
        };
        value.clamp(variable.min, most)
    }

    fn targets(&self, slots: &[TargetSlotSpec], relations: &[TargetRelationRule]) -> AnswerSpec {
        let rank = |_: &TargetSlotSpec, option: &TargetOption| match option.target {
            TargetRef::Player { seat } if seat == self.seat => -100,
            TargetRef::Player { seat } => 118 - self.life(seat),
            TargetRef::Object { handle } => match self.permanent(handle) {
                Some(permanent) if permanent.controller == self.seat => -25,
                Some(permanent) => 96 + power(permanent) * 12 + toughness(permanent) * 2,
                None => 5,
            },
        };
        let wanted = |slot: &TargetSlotSpec| slot.min.max(1).min(slot.max);
        legal::targets(slots, relations, self.observation, wanted, rank)
    }

    fn attackers(&self, attackers: &[AttackerSpec]) -> AnswerSpec {
        let strongest_blocker = self
            .observation
            .into_iter()
            .flat_map(|observation| &observation.players)
            .filter(|player| player.seat != self.seat)
            .flat_map(|player| &player.battlefield)
            .filter(|permanent| !permanent.tapped && is_creature(permanent))
            .map(power)
            .max()
            .unwrap_or(0);
        let goes = |attacker: &&AttackerSpec| {
            attacker.must_attack
                || self.observation.is_none()
                || self.permanent(attacker.attacker).is_some_and(|permanent| {
                    let evasive = ["flying", "vigilance", "deathtouch", "first_strike"];
                    power(permanent) > 0
                        && (toughness(permanent) > strongest_blocker
                            || power(permanent) >= 3
                            || evasive.iter().any(|keyword| has(permanent, keyword)))
                })
        };
        let attacks = attackers
            .iter()
            .filter(goes)
            .filter_map(|attacker| {
                let target = legal::attack_targets(attacker).min_by_key(|target| match target {
                    AttackTargetRef::Player { seat } if *seat == self.seat => i32::MAX,
                    AttackTargetRef::Player { seat } => self.life(*seat),
                    AttackTargetRef::Planeswalker { .. } => 100,
                    AttackTargetRef::Battle { .. } => 110,
                })?;
                Some(AttackPick {
                    attacker: attacker.attacker,
                    target,
                })
            })
            .collect();
        AnswerSpec::Attackers {
            attacks,
            bands: Vec::new(),
        }
    }

    fn blockers(&self, blockers: &[BlockerSpec], constraints: &[AttackerConstraint]) -> AnswerSpec {
        // The prompt does not always list what a creature with menace needs.
        let least = |attacker| {
            let menace = self
                .permanent(attacker)
                .is_some_and(|permanent| has(permanent, "menace"));
            if menace { 2 } else { 1 }
        };
        legal::blocks(blockers, constraints, least, |blocker, open| {
            open.iter()
                .filter_map(|&attacker| Some((self.block_score(blocker, attacker)?, attacker)))
                .max_by_key(|&(score, attacker)| (score, Reverse(attacker)))
                .map(|(_, attacker)| attacker)
        })
    }

    /// How much the seat likes the block, or `None` when it would not do it.
    fn block_score(&self, blocker: &BlockerSpec, attacker: ObjHandle) -> Option<i32> {
        let (Some(own), Some(other)) = (self.permanent(blocker.blocker), self.permanent(attacker))
        else {
            return blocker.must_block.then_some(0);
        };
        let attack = power(other);
        let kills = power(own) >= toughness(other) || has(own, "deathtouch");
        let survives = toughness(own) > attack && !has(other, "deathtouch");
        match (kills, survives) {
            (true, true) => Some(200 + attack * 10),
            (false, true) => Some(100 + attack * 6),
            (true, false) if attack >= power(own) => Some(65 + attack * 5),
            _ if blocker.must_block || attack >= 4 => Some(25 + attack * 3),
            _ => None,
        }
    }
}

fn power(permanent: &PermanentView) -> i32 {
    permanent.derived.power.unwrap_or(0)
}

fn toughness(permanent: &PermanentView) -> i32 {
    permanent.derived.toughness.unwrap_or(0)
}

fn is_creature(permanent: &PermanentView) -> bool {
    permanent
        .derived
        .types
        .iter()
        .any(|kind| kind == "Creature")
}

fn has(permanent: &PermanentView, keyword: &str) -> bool {
    permanent.derived.keywords.iter().any(|held| match held {
        KeywordInstance::Simple { name }
        | KeywordInstance::WithCost { name, .. }
        | KeywordInstance::WithQuality { name, .. }
        | KeywordInstance::WithAmount { name, .. } => name.eq_ignore_ascii_case(keyword),
    })
}

fn is_basic_land(card: &CardRef) -> bool {
    matches!(
        card.face_name.as_str(),
        "Plains" | "Island" | "Swamp" | "Mountain" | "Forest" | "Wastes"
    )
}
