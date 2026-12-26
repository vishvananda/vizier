//! A static replacement of a player's draw by a short body (rules 121.6 and
//! 614.11), and the integer operands that `RestrictionKind::ReplaceDraw` holds.
//!
//! The body takes no choice. The draw is not committed, the steps happen in
//! its place in printed order, and the draws that remain go on after them
//! (rule 121.6b).
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::ProtectedPlayers;

/// The most steps of one body. It bounds the work of one replaced draw.
pub const MAXIMUM_DRAW_RULE_STEPS: usize = 4;

/// The most cards that one step draws.
pub const MAXIMUM_DRAW_RULE_CARDS: u16 = 16;

/// The player who performs a step of the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawRulePlayer {
    /// The player whose draw is replaced.
    Drawing,
    /// The controller of the rule's source.
    Controller,
}

/// One instruction of the body. A drawn card is its own event, which other
/// replacements can change (rules 121.2 and 616.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawRuleStep {
    /// The drawing player draws.
    Draw {
        count: u16,
    },
    LoseLife {
        player: DrawRulePlayer,
        amount: u32,
    },
    /// The controller wins the game (rule 104.2b).
    WinGame,
    /// Put counters of a kind, by its runtime tag, on the rule's source.
    SourceCounters {
        counter: i64,
        amount: u32,
    },
    /// The event body of the rule's ability, which resolves after the draws
    /// of the same instruction (rule 615.5 states the same order for
    /// prevention). It reads and moves no card of a hand or a library.
    EventBody,
}

/// Whose draws the rule replaces and what happens instead. A body without a
/// step skips the draw (rule 614.10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawRule {
    pub players: ProtectedPlayers,
    /// "You may ... instead": the drawing player can keep the draw.
    pub optional: bool,
    /// "Except the first one you draw in each of your draw steps": the rule
    /// does not watch that draw of the drawing player.
    pub except_first_in_draw_step: bool,
    /// "The first time you would draw a card each turn": only the first draw
    /// of the turn that the rule watches, also when the player proposed it
    /// before the rule was there.
    pub first_each_turn: bool,
    pub steps: Vec<DrawRuleStep>,
}

const DRAW: i64 = 1;
const LOSE_DRAWING: i64 = 2;
const LOSE_CONTROLLER: i64 = 3;
const WIN: i64 = 4;
const COUNTERS: i64 = 5;
const EVENT_BODY: i64 = 6;

impl DrawRule {
    /// The number of operands before the steps, and of each step.
    const HEAD: usize = 2;
    const STEP: usize = 3;

    /// Whether `count` operands can state a rule.
    #[must_use]
    pub const fn has_arity(count: usize) -> bool {
        count >= Self::HEAD
            && (count - Self::HEAD).is_multiple_of(Self::STEP)
            && (count - Self::HEAD) / Self::STEP <= MAXIMUM_DRAW_RULE_STEPS
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.players != ProtectedPlayers::None
            // The record of the first draw leaves out the first of the step.
            && (!self.first_each_turn || self.except_first_in_draw_step)
            && self.steps.len() <= MAXIMUM_DRAW_RULE_STEPS
            && self.steps.iter().all(|step| match step {
                DrawRuleStep::Draw { count, .. } => (1..=MAXIMUM_DRAW_RULE_CARDS).contains(count),
                DrawRuleStep::LoseLife { amount, .. }
                | DrawRuleStep::SourceCounters { amount, .. } => *amount > 0,
                DrawRuleStep::WinGame | DrawRuleStep::EventBody => true,
            })
    }

    /// Whether a step reads the rule's source, so that two equal rules of
    /// different sources still differ in what they do.
    #[must_use]
    pub fn reads_source(&self) -> bool {
        self.steps.iter().any(|step| {
            matches!(
                step,
                DrawRuleStep::SourceCounters { .. } | DrawRuleStep::EventBody
            )
        })
    }

    #[must_use]
    pub fn operands(&self) -> Vec<i64> {
        let flags = i64::from(self.optional)
            + 2 * i64::from(self.except_first_in_draw_step)
            + 4 * i64::from(self.first_each_turn);
        let mut operands = vec![self.players.tag(), flags];
        for step in &self.steps {
            operands.extend(match step {
                DrawRuleStep::Draw { count } => [DRAW, i64::from(*count), 0],
                DrawRuleStep::LoseLife { player, amount } => [
                    match player {
                        DrawRulePlayer::Drawing => LOSE_DRAWING,
                        DrawRulePlayer::Controller => LOSE_CONTROLLER,
                    },
                    i64::from(*amount),
                    0,
                ],
                DrawRuleStep::WinGame => [WIN, 0, 0],
                DrawRuleStep::EventBody => [EVENT_BODY, 0, 0],
                DrawRuleStep::SourceCounters { counter, amount } => {
                    [COUNTERS, i64::from(*amount), *counter]
                }
            });
        }
        operands
    }

    /// The rule that `operands` state. Refuses any operand that the rule does
    /// not hold exactly.
    #[must_use]
    pub fn from_operands(operands: &[i64]) -> Option<Self> {
        if !Self::has_arity(operands.len()) {
            return None;
        }
        let players = ProtectedPlayers::from_tag(operands[0])?;
        let flags = operands[1];
        if !(0..8).contains(&flags) {
            return None;
        }
        let steps = operands[Self::HEAD..]
            .as_chunks::<{ Self::STEP }>()
            .0
            .iter()
            .map(|step| Self::step(step))
            .collect::<Option<Vec<_>>>()?;
        let rule = Self {
            players,
            optional: flags & 1 != 0,
            except_first_in_draw_step: flags & 2 != 0,
            first_each_turn: flags & 4 != 0,
            steps,
        };
        rule.is_valid().then_some(rule)
    }

    fn step(operands: &[i64]) -> Option<DrawRuleStep> {
        let [code, amount, counter] = *operands else {
            return None;
        };
        if code != COUNTERS && counter != 0 {
            return None;
        }
        let life = || u32::try_from(amount).ok();
        Some(match code {
            DRAW => DrawRuleStep::Draw {
                count: u16::try_from(amount).ok()?,
            },
            LOSE_DRAWING => DrawRuleStep::LoseLife {
                player: DrawRulePlayer::Drawing,
                amount: life()?,
            },
            LOSE_CONTROLLER => DrawRuleStep::LoseLife {
                player: DrawRulePlayer::Controller,
                amount: life()?,
            },
            WIN if amount == 0 => DrawRuleStep::WinGame,
            EVENT_BODY if amount == 0 => DrawRuleStep::EventBody,
            COUNTERS => DrawRuleStep::SourceCounters {
                counter,
                amount: life()?,
            },
            _ => return None,
        })
    }
}
