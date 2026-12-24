//! Replay the public source choices, life offers and replaced bodies for one
//! draw at a time.
use std::collections::{BTreeMap, VecDeque};

use vizier_content_magic::{ProgramId, StaticRestriction};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{DrawRule, DrawRuleStep};

use super::super::draw_replacement_rules::{self, DrawRuleKind};
use super::super::query::RulesQuery;
use super::RuleReplacementSelection;
use super::{EngineFault, MagicEngine, PendingReplacementOption, ReplacementChoiceKind};
use crate::state::MagicState;

/// The most draws and steps that the bodies of one draw can leave. Each rule
/// applies once to a draw (rule 614.5), so only many rules that each draw
/// several cards can reach it.
const MAXIMUM_REPLACEMENT_ITEMS: usize = 1023;

/// The occurrence numbers of one instructed draw and of the draws that bodies
/// make in its place, so that a replay finds a draw without the ones before.
const OCCURRENCE_STRIDE: u32 = 1024;

/// The occurrence of the draw at `sub` within the instructed draw `original`.
/// A pack without a body numbers its draws in order.
pub(super) fn occurrence(bodies: bool, original: u32, sub: u32) -> Result<u32, EngineFault> {
    if !bodies {
        return Ok(original);
    }
    original
        .checked_mul(OCCURRENCE_STRIDE)
        .and_then(|first| first.checked_add(sub))
        .ok_or(EngineFault::DrawCountOverflow)
}

/// The instructed draw of an occurrence and the draw within it.
pub(super) const fn draw_of(bodies: bool, occurrence: u32) -> (u32, u32) {
    if bodies {
        (
            occurrence / OCCURRENCE_STRIDE,
            occurrence % OCCURRENCE_STRIDE,
        )
    } else {
        (occurrence, 0)
    }
}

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

/// One rule that puts its body in place of a draw.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct BodyRule {
    source: ObjectId,
    program: ProgramId,
    ordinal: u16,
    optional: bool,
}

impl BodyRule {
    const fn key(self) -> (ObjectId, ProgramId, u16) {
        (self.source, self.program, self.ordinal)
    }
}

/// The replacements that the drawing player orders (rule 616.1).
#[derive(Default)]
pub(super) struct Candidates {
    reveals: Vec<RevealRule>,
    bodies: Vec<BodyRule>,
    /// Dredge and draw step skips that can also replace this draw.
    others: Vec<PendingReplacementOption>,
}

impl Candidates {
    /// Whether one of them must apply, so that the player can't keep the draw.
    fn mandatory(&self) -> bool {
        !self.reveals.is_empty() || self.bodies.iter().any(|rule| !rule.optional)
    }
}

pub(super) enum DenialOffer {
    Order(Candidates),
    Payment(RevealedDrawDenial),
    /// The one mandatory body that applies without a choice.
    Replace(BodyRule),
    None,
}

impl DenialOffer {
    pub fn options(&self) -> Result<Option<Vec<PendingReplacementOption>>, EngineFault> {
        let (sources, others): (Vec<_>, &[_]) = match self {
            Self::Order(candidates) => (
                candidates
                    .reveals
                    .iter()
                    .map(|rule| rule.source)
                    .chain(candidates.bodies.iter().map(|rule| rule.source))
                    .collect(),
                candidates.others.as_slice(),
            ),
            Self::Payment(denial) => (vec![denial.source], &[]),
            Self::Replace(_) | Self::None => return Ok(None),
        };
        sources
            .into_iter()
            .map(|source| PendingReplacementOption {
                id: 0,
                kind: ReplacementChoiceKind::SkipDraw,
                source: Some(source),
                effect: None,
            })
            .chain(others.iter().copied())
            .enumerate()
            .map(|(index, option)| {
                let id =
                    u32::try_from(index + 1).map_err(|_| EngineFault::InvalidInFlightChoices)?;
                Ok(PendingReplacementOption { id, ..option })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }

    /// Whether the player must choose one of the options.
    pub fn requires_order(&self) -> bool {
        match self {
            Self::Order(candidates) => candidates.mandatory(),
            Self::Payment(_) | Self::Replace(_) | Self::None => false,
        }
    }

    pub fn program(&self, source: ObjectId) -> Option<ProgramId> {
        match self {
            Self::Order(candidates) => candidates
                .reveals
                .iter()
                .map(|rule| (rule.source, rule.program))
                .chain(
                    candidates
                        .bodies
                        .iter()
                        .map(|rule| (rule.source, rule.program)),
                )
                .find(|(candidate, _)| *candidate == source)
                .map(|(_, program)| program),
            Self::Payment(denial) if denial.source == source => Some(denial.program),
            Self::Payment(_) | Self::Replace(_) | Self::None => None,
        }
    }
}

pub(super) enum DenialAnswer {
    Continue,
    Denied(RevealedDrawDenial),
    OtherReplacement,
    /// The chosen body happens in place of the draw.
    Replaced(BodyRule),
    /// The player declines each optional body and draws.
    Kept,
}

/// A step of a body that is not a draw, with the players it names.
#[derive(Clone, Copy)]
pub(super) struct BodyStep {
    pub step: DrawRuleStep,
    pub source: ObjectId,
    /// The program of the rule, which names the ability of an event body.
    pub program: ProgramId,
    pub drawing: PlayerId,
    pub controller: PlayerId,
}

/// What is left to happen for one original draw.
pub(super) enum Queued {
    Draw {
        /// The draw that was instructed, and not one that a body makes.
        original: bool,
    },
    Step(BodyStep),
}

enum Pending {
    Draw {
        original: bool,
        revealed_by: Vec<ObjectId>,
        bodies: Vec<(ObjectId, ProgramId, u16)>,
    },
    Step(BodyStep),
}

/// What the engine reads about a draw step to list the other replacements.
#[derive(Clone, Copy)]
pub(super) struct DrawStepContext {
    pub draw_step: bool,
    pub turn_draw_step: bool,
    /// The player already drew a card in this draw step.
    pub drew: bool,
}

#[derive(Default)]
pub(super) struct DenialProgress {
    /// Amount of life committed by each payer across this draw request.
    committed: BTreeMap<PlayerId, i64>,
    /// Cards already removed from this player's library by this request.
    pub consumed: usize,
    /// The player drew one of them.
    drew: bool,
    /// Applied sources, including the active one, for this draw only.
    applied: Vec<ObjectId>,
    /// Applied bodies of this draw and of the draws that led to it.
    replaced_by: Vec<(ObjectId, ProgramId, u16)>,
    active: Option<RevealRule>,
    /// The cards that the earlier draws of this request dredged.
    dredged: Vec<ObjectId>,
    declined: usize,
    queue: VecDeque<Pending>,
    queued: usize,
    /// The state after the earlier draws of this request, where a condition of
    /// a rule can differ from the current one.
    pub view: Option<Box<MagicState>>,
}

impl DenialProgress {
    /// The current draw is not replaced, so the player draws the card.
    pub fn keep(&mut self) {
        self.consumed += 1;
        self.drew = true;
    }

    /// A dredge replaced the current draw: its card leaves the graveyard and
    /// `count` cards leave the library.
    pub fn dredge(&mut self, source: ObjectId, count: u32) -> Result<(), EngineFault> {
        self.consumed += usize::try_from(count).map_err(|_| EngineFault::DrawCountOverflow)?;
        self.dredged.push(source);
        Ok(())
    }

    /// What the earlier draws of this request already take.
    pub fn taken(&self) -> super::super::dredge::Taken<'_> {
        super::super::dredge::Taken {
            consumed: self.consumed,
            dredged: &self.dredged,
        }
    }

    /// Queue the next instructed draw.
    pub fn start_original(&mut self) {
        self.queued = 0;
        self.view = None;
        self.queue.push_back(Pending::Draw {
            original: true,
            revealed_by: Vec::new(),
            bodies: Vec::new(),
        });
    }

    /// The next draw or step of the current instructed draw.
    pub fn next_item(&mut self) -> Option<Queued> {
        Some(match self.queue.pop_front()? {
            Pending::Draw {
                original,
                revealed_by,
                bodies,
            } => {
                self.applied = revealed_by;
                self.replaced_by = bodies;
                self.active = None;
                self.declined = 0;
                Queued::Draw { original }
            }
            Pending::Step(step) => Queued::Step(step),
        })
    }

    /// The next draw of the current instructed draw, past the steps.
    pub fn next_draw(&mut self) -> Result<(), EngineFault> {
        loop {
            match self.next_item() {
                Some(Queued::Draw { .. }) => return Ok(()),
                Some(Queued::Step(_)) => {}
                None => return Err(EngineFault::InvalidInFlightChoices),
            }
        }
    }

    pub fn revealed(&self) -> bool {
        !self.applied.is_empty()
    }

    fn apply_rule(&mut self, rule: RevealRule) {
        self.applied.push(rule.source);
        self.active = Some(rule);
        self.declined = 0;
    }

    /// Put the body of `rule` in place of the current draw.
    pub fn expand(
        &mut self,
        engine: &MagicEngine,
        drawing: PlayerId,
        rule: BodyRule,
    ) -> Result<(), EngineFault> {
        let body = body_of(engine, rule)?;
        let controller = self
            .query(engine)
            .controller(rule.source)
            .ok_or(EngineFault::InvalidInFlightSource)?;
        let mut bodies = self.replaced_by.clone();
        bodies.push(rule.key());
        // The last step goes first, so that the queue keeps the printed order.
        for step in body.steps.iter().rev() {
            let DrawRuleStep::Draw { count } = *step else {
                self.count_items(1)?;
                self.queue.push_front(Pending::Step(BodyStep {
                    step: *step,
                    source: rule.source,
                    program: rule.program,
                    drawing,
                    controller,
                }));
                continue;
            };
            self.count_items(usize::from(count))?;
            for _ in 0..count {
                self.queue.push_front(Pending::Draw {
                    original: false,
                    revealed_by: self.applied.clone(),
                    bodies: bodies.clone(),
                });
            }
        }
        Ok(())
    }

    fn count_items(&mut self, items: usize) -> Result<(), EngineFault> {
        self.queued += items;
        if self.queued > MAXIMUM_REPLACEMENT_ITEMS {
            return Err(EngineFault::DrawCountOverflow);
        }
        Ok(())
    }

    /// Drop the rest of the current instructed draw.
    pub fn stop(&mut self) {
        self.queue.clear();
    }

    fn query<'a>(&'a self, engine: &'a MagicEngine) -> RulesQuery<'a> {
        match self.view.as_deref() {
            Some(state) => engine.query_environment().query(state),
            None => engine.rules_query(),
        }
    }

    /// The replacements that apply to the current draw and that have not
    /// applied to it yet (rules 614.5 and 616.2).
    fn candidates(
        &self,
        engine: &MagicEngine,
        drawing: PlayerId,
        context: DrawStepContext,
    ) -> Result<Candidates, EngineFault> {
        let mut candidates = Candidates::default();
        let applied = crate::game::event_body::applied_rules(engine.rules_query());
        for rule in draw_replacement_rules::live(self.query(engine), drawing)? {
            if applied.contains(&rule.source) {
                continue;
            }
            match rule.kind {
                DrawRuleKind::RevealWithLifePayment(life) => {
                    if !self.applied.contains(&rule.source) {
                        candidates.reveals.push(RevealRule {
                            source: rule.source,
                            program: rule.program,
                            life,
                        });
                    }
                }
                DrawRuleKind::Body {
                    optional,
                    except_first,
                } => {
                    if except_first && context.draw_step && !context.drew && !self.drew {
                        continue;
                    }
                    let body = BodyRule {
                        source: rule.source,
                        program: rule.program,
                        ordinal: rule.ordinal,
                        optional,
                    };
                    if !self.replaced_by.contains(&body.key()) {
                        candidates.bodies.push(body);
                    }
                }
                DrawRuleKind::OptionalSkipWithAttackRestriction
                | DrawRuleKind::OptionalTurnDrawWithLifeGain(_)
                | DrawRuleKind::RevealCreature
                | DrawRuleKind::SkipDrawStep => {}
            }
        }
        if !candidates.bodies.is_empty() {
            if context.draw_step {
                candidates.others =
                    super::draw_source_options(engine, drawing, context.turn_draw_step)?;
            }
            super::super::dredge::append_options(
                engine.rules_query(),
                drawing,
                self.taken(),
                &mut candidates.others,
            )?;
        }
        Ok(candidates)
    }

    /// Once a replacement is selected, offer its payment in APNAP order.
    /// After everyone declines, repeat with the remaining replacements.
    pub fn offer(
        &mut self,
        engine: &MagicEngine,
        drawing: PlayerId,
        context: DrawStepContext,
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
            let candidates = self.candidates(engine, drawing, context)?;
            match (
                candidates.reveals.as_slice(),
                candidates.bodies.as_slice(),
                candidates.others.as_slice(),
            ) {
                ([], [], _) => return Ok(DenialOffer::None),
                ([rule], [], _) => self.apply_rule(*rule),
                ([], [first, rest @ ..], [])
                    if !first.optional && self.interchangeable(engine, *first, rest)? =>
                {
                    return Ok(DenialOffer::Replace(*first));
                }
                _ => return Ok(DenialOffer::Order(candidates)),
            }
        }
    }

    /// Whether the order of these bodies can't change what happens: equal
    /// mandatory bodies of one controller that do not read their source.
    fn interchangeable(
        &self,
        engine: &MagicEngine,
        first: BodyRule,
        rest: &[BodyRule],
    ) -> Result<bool, EngineFault> {
        if rest.is_empty() {
            return Ok(true);
        }
        let body = body_of(engine, first)?;
        if body.reads_source() {
            return Ok(false);
        }
        let query = self.query(engine);
        let controller = query.controller(first.source);
        for rule in rest {
            if rule.optional
                || body_of(engine, *rule)? != body
                || query.controller(rule.source) != controller
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn answer(
        &mut self,
        offer: DenialOffer,
        answer: &RuleReplacementSelection,
    ) -> Result<DenialAnswer, EngineFault> {
        let source = answer.selected.and_then(|option| option.source);
        match offer {
            DenialOffer::Order(candidates) => {
                if let Some(rule) = candidates.reveals.iter().find(|rule| {
                    source == Some(rule.source) && answer.applied_program == Some(rule.program)
                }) {
                    self.apply_rule(*rule);
                    return Ok(DenialAnswer::Continue);
                }
                if let Some(rule) = candidates.bodies.iter().find(|rule| {
                    source == Some(rule.source) && answer.applied_program == Some(rule.program)
                }) {
                    return Ok(DenialAnswer::Replaced(*rule));
                }
                if answer.selected.is_some_and(|selected| {
                    candidates
                        .others
                        .iter()
                        .any(|option| option.source == selected.source)
                }) {
                    return Ok(DenialAnswer::OtherReplacement);
                }
                if answer.selected.is_none() && !candidates.mandatory() {
                    return Ok(DenialAnswer::Kept);
                }
                Err(EngineFault::InvalidInFlightChoices)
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
            DenialOffer::Replace(_) => Err(EngineFault::InvalidInFlightChoices),
            DenialOffer::None => {
                if answer.applied_program.is_some() && answer.selected.is_none() {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                Ok(DenialAnswer::OtherReplacement)
            }
        }
    }
}

fn body_of(engine: &MagicEngine, rule: BodyRule) -> Result<&DrawRule, EngineFault> {
    if let Some(StaticRestriction::DrawRule(body)) = engine.pack.static_restriction(rule.program) {
        Ok(body)
    } else {
        Err(EngineFault::InvalidInFlightSource)
    }
}
