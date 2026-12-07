//! Replay the public source choices and life offers for one draw at a time.
use std::collections::BTreeMap;

use vizier_content_magic::ProgramId;
use vizier_core::{ObjectId, PlayerId};

use super::super::draw_replacement_rules::{self, DrawRuleKind};
use super::RuleReplacementSelection;
use super::{EngineFault, MagicEngine, PendingReplacementOption, ReplacementChoiceKind};

#[derive(Clone, Copy)]
pub(super) struct RevealedDrawDenial {
    pub payer: PlayerId,
    pub source: ObjectId,
    pub program: ProgramId,
    pub life: i64,
}

#[derive(Clone, Copy)]
pub(super) struct RevealRule {
    source: ObjectId,
    program: ProgramId,
    life: i64,
}

pub(super) enum DenialOffer {
    Order(Vec<RevealRule>),
    Payment(RevealedDrawDenial),
    None,
}

impl DenialOffer {
    pub fn options(&self) -> Result<Option<Vec<PendingReplacementOption>>, EngineFault> {
        let sources = match self {
            Self::Order(rules) => rules.iter().map(|rule| rule.source).collect(),
            Self::Payment(denial) => vec![denial.source],
            Self::None => return Ok(None),
        };
        sources
            .into_iter()
            .enumerate()
            .map(|(index, source)| {
                let id =
                    u32::try_from(index + 1).map_err(|_| EngineFault::InvalidInFlightChoices)?;
                Ok(PendingReplacementOption {
                    id,
                    kind: ReplacementChoiceKind::SkipDraw,
                    source: Some(source),
                    effect: None,
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }

    pub fn program(&self, source: ObjectId) -> Option<ProgramId> {
        match self {
            Self::Order(rules) => rules
                .iter()
                .find(|rule| rule.source == source)
                .map(|rule| rule.program),
            Self::Payment(denial) if denial.source == source => Some(denial.program),
            Self::Payment(_) | Self::None => None,
        }
    }
}

pub(super) enum DenialAnswer {
    Continue,
    Denied(RevealedDrawDenial),
    OtherReplacement,
}

#[derive(Default)]
pub(super) struct DenialProgress {
    /// Amount of life committed by each payer across this draw request.
    committed: BTreeMap<PlayerId, i64>,
    /// Cards already removed from this player's library by this request.
    pub consumed: usize,
    /// Applied sources, including the active one, for this draw only.
    applied: Vec<ObjectId>,
    active: Option<RevealRule>,
    declined: usize,
}

impl DenialProgress {
    pub fn begin_draw(&mut self) {
        self.applied.clear();
        self.active = None;
        self.declined = 0;
    }

    pub fn revealed(&self) -> bool {
        !self.applied.is_empty()
    }

    fn apply_rule(&mut self, rule: RevealRule) {
        self.applied.push(rule.source);
        self.active = Some(rule);
        self.declined = 0;
    }

    /// Once a replacement is selected, offer its payment in APNAP order.
    /// After everyone declines, repeat with the remaining replacements.
    pub fn offer(
        &mut self,
        engine: &MagicEngine,
        drawing: PlayerId,
    ) -> Result<DenialOffer, EngineFault> {
        loop {
            if let Some(rule) = self.active {
                let payer = engine
                    .players_in_apnap_order()
                    .into_iter()
                    .filter(|candidate| {
                        *candidate != drawing
                            && engine.player(*candidate).is_some_and(|state| {
                                let committed = self.committed.get(candidate).copied().unwrap_or(0);
                                state.life.get().saturating_sub(committed) >= rule.life
                            })
                    })
                    .nth(self.declined);
                if let Some(payer) = payer {
                    return Ok(DenialOffer::Payment(RevealedDrawDenial {
                        payer,
                        source: rule.source,
                        program: rule.program,
                        life: rule.life,
                    }));
                }
                self.active = None;
            }
            let unused = draw_replacement_rules::live(engine.rules_query(), drawing)?
                .into_iter()
                .filter_map(|rule| match rule.kind {
                    DrawRuleKind::RevealWithLifePayment(life)
                        if !self.applied.contains(&rule.source) =>
                    {
                        Some(RevealRule {
                            source: rule.source,
                            program: rule.program,
                            life,
                        })
                    }
                    DrawRuleKind::RevealWithLifePayment(_)
                    | DrawRuleKind::OptionalSkipWithAttackRestriction
                    | DrawRuleKind::OptionalTurnDrawWithLifeGain(_)
                    | DrawRuleKind::RevealCreature
                    | DrawRuleKind::SkipDrawStep => None,
                })
                .collect::<Vec<_>>();
            match unused.as_slice() {
                [] => return Ok(DenialOffer::None),
                [rule] => self.apply_rule(*rule),
                [_, _, ..] => return Ok(DenialOffer::Order(unused)),
            }
        }
    }

    pub fn answer(
        &mut self,
        offer: DenialOffer,
        answer: &RuleReplacementSelection,
    ) -> Result<DenialAnswer, EngineFault> {
        let source = answer.selected.and_then(|option| option.source);
        match offer {
            DenialOffer::Order(rules) => {
                let rule = rules
                    .into_iter()
                    .find(|rule| {
                        source == Some(rule.source) && answer.applied_program == Some(rule.program)
                    })
                    .ok_or(EngineFault::InvalidInFlightChoices)?;
                self.apply_rule(rule);
                Ok(DenialAnswer::Continue)
            }
            DenialOffer::Payment(denial) => {
                if answer.selected.is_none() {
                    self.declined += 1;
                    return Ok(DenialAnswer::Continue);
                }
                if source != Some(denial.source) || answer.applied_program != Some(denial.program) {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                *self.committed.entry(denial.payer).or_default() += denial.life;
                self.consumed += 1;
                Ok(DenialAnswer::Denied(denial))
            }
            DenialOffer::None => {
                if answer.applied_program.is_some() && answer.selected.is_none() {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                Ok(DenialAnswer::OtherReplacement)
            }
        }
    }
}
