//! Payment recommendations computed by an independently reconstructed recipient
//! engine. Inputs contain permitted state and an explicit announcement prefix;
//! no damage estimates, source rankings or authoritative checkpoint enter here.

use std::collections::{BTreeMap, BTreeSet};

use super::recipient_payment_budget::Budget;
#[path = "recipient_payment_common.rs"]
mod payment_common;
#[path = "recipient_payment_queue.rs"]
mod payment_queue;
use super::recipient_payment_choices::{self, AdditionalCosts};
use payment_queue::PaymentQueue;
#[path = "recipient_payment_hidden_fence.rs"]
mod hidden_fence;
use hidden_fence::HiddenFence;
use vizier_core::{ObjectId, PlayerId};

use super::{
    AnalysisHandle, MAX_SIMULATION_ACTIONS, PaymentPosition, PaymentTransition,
    SemanticSearchRequest, SimulationAction, SimulationActionKind, SimulationDecision,
    SimulationError,
};
use crate::bot_search::Deadline;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::game::payment_rank::{PaymentRank, SourceRank, SourceRanks};
use crate::state::{ObjectRole, StackAbilityKind, StackChoices, VariableId, ZoneKind};
use crate::{AbilityActivation, CardPack, MagicEngine, ManaAbilityActivation, VisibleActionKind};

/// Independent alternatives, not a sequence of spells the player can cast.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PaymentOpportunities {
    /// Mana-payable spells/abilities, regardless of the current timing window.
    /// Targets and additional choices still have to be legal when announced.
    pub affordable: u32,
    /// Actual cast/activation offers in the resulting priority window.
    pub offered_now: u32,
}

/// How far payment comparison may execute beyond the atomic payment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PaymentOutcomeScope {
    /// Compare actual cost/resource results; do not pass priority, resolve
    /// payment triggers or evaluate future castability in a hypothesis.
    CostBoundary,
    /// Optional bot forecast: resolve new payment triggers assuming passes,
    /// then rank future opportunities in the request's declared hypothesis.
    #[default]
    TriggerForecast,
}

#[derive(Debug, Clone)]
pub struct RecipientPaymentPlan {
    /// One complete payment, never a different announcement.
    pub decision: SimulationDecision,
    pub life_after: i64,
    /// None at the cost boundary: future opportunities were not evaluated.
    pub opportunities: Option<PaymentOpportunities>,
    /// Trigger evaluation assumes all players pass. Hidden-zone contents come
    /// from the request's declared hypothesis, never from the live host.
    pub assumes_no_responses: bool,
    /// Compared inside the recipient engine using its own object bindings,
    /// never by comparing presentation handles from different epochs.
    pub changed_from_announcement: bool,
}

#[derive(Debug)]
pub struct RecipientPaymentReport {
    pub plan: Option<RecipientPaymentPlan>,
    pub candidates: usize,
    pub nodes: u32,
    /// An incomplete bounded comparison is a recommendation, never a proof.
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct PaymentPlanningLimits {
    pub nodes: u32,
    pub candidates: usize,
    pub work_per_transition: u32,
    pub max_rules_work: u64,
    pub deadline: Option<Deadline>,
    pub outcome_scope: PaymentOutcomeScope,
}

impl Default for PaymentPlanningLimits {
    fn default() -> Self {
        Self {
            nodes: 4096,
            candidates: 128,
            work_per_transition: 65_536,
            max_rules_work: 400_000,
            deadline: None,
            outcome_scope: PaymentOutcomeScope::TriggerForecast,
        }
    }
}

/// Reconstruct one explicitly sampled recipient hypothesis and replay the
/// player's announcement. The original host is not consulted or retained.
///
/// # Errors
/// Rejects invalid budgets, unsupported roots and a prefix that does not reach
/// the recipient's own cast/activation payment. An empty prefix requires that
/// payment to be open in the root already. Unsupported extra payment
/// choices remain manual. A deadline belongs to a dedicated worker/watchdog.
pub fn plan_recipient_payment(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    limits: PaymentPlanningLimits,
) -> Result<RecipientPaymentReport, SimulationError> {
    plan_recipient_payment_inner(pack, request, limits, false)
}

/// Provisional drag preview. Complete representative legal announcement choices
/// only in the independent engine; the player still makes every real choice.
///
/// # Errors
/// Rejects unsupported announcements, private choices and exceeded budgets.
pub fn preview_recipient_payment(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    limits: PaymentPlanningLimits,
) -> Result<RecipientPaymentReport, SimulationError> {
    plan_recipient_payment_inner(pack, request, limits, true)
}

fn plan_recipient_payment_inner(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    limits: PaymentPlanningLimits,
    preview: bool,
) -> Result<RecipientPaymentReport, SimulationError> {
    let (position, remaining_limits) = materialize_position(pack, request, limits)?;
    // A delivered payment prompt is already the announcement boundary. Do not
    // replay the cast, or infer an announcement from an ordinary/mode root.
    if request.prefix.is_empty()
        && !matches!(
            position
                .engine()
                .in_flight
                .as_ref()
                .map(|pending| &pending.stage),
            Some(InFlightStage::Payment(_))
        )
    {
        return Err(SimulationError::InvalidAction);
    }
    preview_position(position, remaining_limits, preview)
}

pub(super) fn materialize_position(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    limits: PaymentPlanningLimits,
) -> Result<(PaymentPosition, PaymentPlanningLimits), SimulationError> {
    materialize_position_with(pack, request, limits, |_| Ok(()))
}

pub(super) fn materialize_position_with(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    limits: PaymentPlanningLimits,
    mut observe: impl FnMut(&PaymentPosition) -> Result<(), SimulationError>,
) -> Result<(PaymentPosition, PaymentPlanningLimits), SimulationError> {
    if request.worlds != 1
        || request.prefix.len() > 32
        || limits.nodes == 0
        || limits.nodes > 4096
        || limits.candidates == 0
        || limits.candidates > 128
        || limits.work_per_transition == 0
        || limits.work_per_transition > 1_000_000
        || limits.max_rules_work == 0
        || limits.max_rules_work > 4_000_000
    {
        return Err(SimulationError::WorkBudget);
    }
    let mut position = PaymentPosition::from_request(pack, request, limits.outcome_scope)?;
    observe(&position)?;
    let mut remaining_limits = limits;
    for action in request.prefix {
        if limits.deadline.is_some_and(Deadline::passed) {
            return Err(SimulationError::WorkBudget);
        }
        validate_cost_queries(&position, limits.outcome_scope)?;
        let remaining = u32::try_from(remaining_limits.max_rules_work).unwrap_or(u32::MAX);
        let PaymentTransition::Complete {
            position: next,
            work_used,
            ..
        } = position.fork_after(action, limits.work_per_transition.min(remaining))?
        else {
            return Err(SimulationError::WorkBudget);
        };
        if matches!(
            action.kind,
            SimulationActionKind::ActivateMana { .. }
                | SimulationActionKind::ActivateSpecialMana(_)
        ) && !position.kept_priority_in(&next)
        {
            return Err(SimulationError::InvalidAction);
        }
        remaining_limits.max_rules_work = remaining_limits
            .max_rules_work
            .saturating_sub(u64::from(work_used));
        position = next;
        validate_cost_queries(&position, limits.outcome_scope)?;
        observe(&position)?;
    }
    if position.actor() != request.graph.viewer {
        return Err(SimulationError::InvalidAction);
    }
    Ok((position, remaining_limits))
}

pub(super) fn validate_cost_queries(
    position: &PaymentPosition,
    scope: PaymentOutcomeScope,
) -> Result<(), SimulationError> {
    if scope == PaymentOutcomeScope::CostBoundary && position.terminal().is_none() {
        position
            .engine()
            .validate_recipient_payment_mana_queries(position.payer())?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "recipient_payment_query_tests.rs"]
mod query_tests;

#[cfg(test)]
#[path = "recipient_payment_resolution_tests.rs"]
mod resolution_tests;

pub(super) fn preview_position(
    position: PaymentPosition,
    remaining_limits: PaymentPlanningLimits,
    preview: bool,
) -> Result<RecipientPaymentReport, SimulationError> {
    preview_position_with(position, remaining_limits, preview, |_, _, _| {})
}

pub(super) fn preview_position_with(
    mut position: PaymentPosition,
    mut remaining_limits: PaymentPlanningLimits,
    preview: bool,
    compare: impl FnMut(&PaymentPosition, &SimulationAction, &PaymentPosition),
) -> Result<RecipientPaymentReport, SimulationError> {
    validate_cost_queries(&position, remaining_limits.outcome_scope)?;
    if preview {
        let mut budget = Budget {
            limits: remaining_limits,
            nodes: 0,
            work: 0,
            truncated: false,
        };
        for _ in 0..16 {
            if matches!(
                position
                    .engine()
                    .in_flight
                    .as_ref()
                    .map(|pending| &pending.stage),
                Some(InFlightStage::Payment(_))
            ) {
                break;
            }
            // Do not preview through resolution or costs that consume objects.
            if !matches!(
                position
                    .engine()
                    .in_flight
                    .as_ref()
                    .map(|pending| &pending.stage),
                Some(
                    InFlightStage::Modes { .. }
                        | InFlightStage::Variables { .. }
                        | InFlightStage::Targets { .. }
                )
            ) {
                return Err(SimulationError::InvalidAction);
            }
            let actions = position.legal_actions(MAX_SIMULATION_ACTIONS)?;
            let choice = actions
                .actions
                .iter()
                .find(|action| {
                    matches!(
                        action.kind,
                        SimulationActionKind::ChooseModes(_)
                            | SimulationActionKind::ChooseVariables(_)
                            | SimulationActionKind::ChooseTarget(_)
                            | SimulationActionKind::ChooseTargets(_)
                    )
                })
                .ok_or(SimulationError::InvalidAction)?;
            position = budget
                .step(&position, choice)?
                .ok_or(SimulationError::WorkBudget)?;
        }
        remaining_limits.nodes = remaining_limits.nodes.saturating_sub(budget.nodes);
        remaining_limits.max_rules_work =
            remaining_limits.max_rules_work.saturating_sub(budget.work);
    }
    // The host compares this selection to the actual client drag preview, using
    // stable bound source identities. A legacy heuristic is not a user preview.
    if preview {
        plan_position_with_costs(
            &position,
            &position,
            &[],
            remaining_limits,
            AdditionalCosts::Provisional,
            compare,
        )
    } else {
        plan_position_with(&position, remaining_limits, compare)
    }
}

pub(super) fn plan_position_with(
    root: &PaymentPosition,
    limits: PaymentPlanningLimits,
    compare: impl FnMut(&PaymentPosition, &SimulationAction, &PaymentPosition),
) -> Result<RecipientPaymentReport, SimulationError> {
    plan_position_with_selected(root, root, &[], limits, compare)
}

pub(super) fn plan_position_with_selected(
    root: &PaymentPosition,
    selected: &PaymentPosition,
    initial: &[SimulationAction],
    limits: PaymentPlanningLimits,
    compare: impl FnMut(&PaymentPosition, &SimulationAction, &PaymentPosition),
) -> Result<RecipientPaymentReport, SimulationError> {
    plan_position_with_costs(
        root,
        selected,
        initial,
        limits,
        AdditionalCosts::Selected,
        compare,
    )
}

fn plan_position_with_costs(
    root: &PaymentPosition,
    selected: &PaymentPosition,
    initial: &[SimulationAction],
    limits: PaymentPlanningLimits,
    costs: AdditionalCosts,
    mut compare: impl FnMut(&PaymentPosition, &SimulationAction, &PaymentPosition),
) -> Result<RecipientPaymentReport, SimulationError> {
    validate_cost_queries(selected, limits.outcome_scope)?;
    let Some(cursor) = selected.engine().in_flight.as_ref() else {
        return Err(SimulationError::InvalidAction);
    };
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return Err(SimulationError::InvalidAction);
    };
    if costs == AdditionalCosts::Selected
        && !selected
            .engine()
            .additional_costs_satisfied(root.payer(), cursor.subject, choices)
    {
        return Err(SimulationError::InvalidAction);
    }
    let protected = super::super::payment::payment_protected_sources(choices);
    let previous_stack = root
        .engine()
        .stack_objects()
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    let hidden = HiddenFence::new(root.engine(), root.actor());
    let battlefield = own_permanents(root.engine(), root.payer());
    let mut budget = Budget {
        limits,
        nodes: 0,
        work: 0,
        truncated: false,
    };
    // Choose floating mana for the current prefix, least flexible first.
    // Recompute after each source: a converter may consume a color that the
    // final spell cannot use. Pay each complete prefix as one whole payment.
    let (staged_root, floating) = selected.staged_auto_floating();
    let mut parts = initial
        .iter()
        .filter(|action| !matches!(action.kind, SimulationActionKind::SpendFloating(_)))
        .map(|action| root.payment_part(action))
        .collect::<Result<Vec<_>, _>>()?;
    parts.extend(floating.into_iter().map(crate::game::PaymentPart::Floating));
    let mut pending = PaymentQueue::new();
    budget.truncated |= !pending.push(staged_root.clone(), initial.to_vec(), parts.clone())?;
    let mut guide = None;
    let mut best = None;
    let mut best_key = None;
    let mut candidates = 0;
    let mut worth = SourceWorth::new(selected, root.payer(), cursor.subject, &protected);
    loop {
        let spent = candidates >= budget.limits.candidates
            || budget.nodes >= budget.limits.nodes
            || limits.deadline.is_some_and(Deadline::passed);
        let next = pending.pop();
        budget.truncated |= spent && next.is_some();
        let Some(payment_queue::Entry {
            position,
            steps,
            parts: held,
            life,
            ..
        }) = next.filter(|_| !spent)
        else {
            // A walk that its bounds stopped proves nothing about payability.
            if best.is_some() || guide.is_some() || !budget.truncated {
                break;
            }
            guide = payment_common::Guide::begin(selected, &mut budget, candidates);
            if guide.is_none() {
                break;
            }
            pending = PaymentQueue::new();
            pending.push(staged_root.clone(), initial.to_vec(), parts.clone())?;
            continue;
        };
        validate_cost_queries(&position, limits.outcome_scope)?;
        // Prioritize production-reported progress so a wide multicolor board
        // reaches complete payments before its frontier fills with shallow
        // permutations. Once a prefix can pay, extra resources are unnecessary.
        // Other orders remain candidates because costs and prevention can matter.
        let (mut actions, complete) =
            recipient_payment_choices::choices(&position, &steps, costs, life)?;
        budget.truncated |= !complete;
        if let Some(guide) = &guide {
            guide.follow(&position, &held, &mut actions);
        }
        // Production order decides between equal prefixes, so offer first
        // the sources that leave the most for a later payment.
        worth.learn(&position, &actions)?;
        actions.sort_by_key(|action| worth.one(action));
        for action in actions {
            let commit = matches!(
                action.kind,
                SimulationActionKind::CommitPayment | SimulationActionKind::Pay(_)
            );
            if !commit {
                let Ok(part) = position.payment_part(&action) else {
                    budget.truncated = true;
                    continue;
                };
                let Some(next) = budget.stage(&position, &action)? else {
                    continue;
                };
                let mut next_steps = steps.clone();
                next_steps.push(action);
                let mut next_parts = held.clone();
                next_parts.push(part);
                let (next, floating) = next.staged_auto_floating();
                next_parts.retain(|part| !matches!(part, crate::game::PaymentPart::Floating(_)));
                next_parts.extend(floating.into_iter().map(crate::game::PaymentPart::Floating));
                budget.truncated |= !pending.push(next, next_steps, next_parts)?;
                continue;
            }
            let Ok(pay) = whole_payment(root, action, &held) else {
                budget.truncated = true;
                continue;
            };
            // A mana-only resolution cost ends before its continuation can draw
            // from a hidden library. Issued whole Pay still resolves fully.
            let next = if limits.outcome_scope == PaymentOutcomeScope::CostBoundary
                && position.engine().has_mana_only_resolution_payment()
            {
                budget.resolution_mana_costs(&position)?
            } else {
                budget.step(root, &pay)?
            };
            let Some(next) = next else {
                break;
            };
            let next_steps = steps.clone();
            candidates += 1;
            let (settled, assumed) = match limits.outcome_scope {
                PaymentOutcomeScope::CostBoundary => (next, false),
                PaymentOutcomeScope::TriggerForecast => {
                    let Some(result) = settle_payment_triggers(next, &previous_stack, &mut budget)?
                    else {
                        continue;
                    };
                    result
                }
            };
            // Newly drawn/discarded hidden cards belong to the sampled world,
            // not the recipient's facts. Such a plan remains manual instead of
            // ranking an invented card's effects or future castability.
            if !hidden.unchanged(settled.engine()) {
                budget.truncated = true;
                continue;
            }
            let player = root.payer();
            let life = settled
                .engine()
                .player(player)
                .ok_or(SimulationError::InvalidAction)?
                .life
                .get();
            let opportunities = match limits.outcome_scope {
                PaymentOutcomeScope::CostBoundary => None,
                PaymentOutcomeScope::TriggerForecast => {
                    Some(remaining_opportunities(&settled, player)?)
                }
            };
            let remaining = own_permanents(settled.engine(), player);
            let consumed = battlefield.difference(&remaining).count();
            let protected_used = protected
                .iter()
                .filter(|source| {
                    !remaining.contains(source)
                || settled.engine().state.active_object(**source).is_some_and(|object|
                    matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped))
                })
                .count();
            let lost = settled
                .terminal()
                .is_some_and(|terminal| !terminal.winners.contains(&player));
            let PaymentRank { kept, spent } = worth.of(&next_steps);
            let key = (
                lost,
                std::cmp::Reverse(life),
                consumed,
                protected_used,
                next_steps.len(),
                kept,
                std::cmp::Reverse(opportunities.map(|value| value.affordable)),
                std::cmp::Reverse(opportunities.map(|value| value.offered_now)),
                spent,
                next_steps.clone(),
            );
            if best_key.as_ref().is_none_or(|old| &key < old) {
                compare(root, &pay, &settled);
                best_key = Some(key);
                best = Some(RecipientPaymentPlan {
                    decision: SimulationDecision { steps: vec![pay] },
                    life_after: life,
                    opportunities,
                    assumes_no_responses: assumed,
                    changed_from_announcement: false,
                });
            }
            if candidates >= budget.limits.candidates {
                budget.truncated = true;
                break;
            }
        }
    }
    Ok(RecipientPaymentReport {
        plan: best,
        candidates,
        nodes: budget.nodes,
        truncated: budget.truncated,
    })
}

/// The one command for the root that pays what a prefix holds. A commit
/// pays the held parts. A Pay that the prefix offers, such as one with a
/// number of life for Phyrexian symbols, names only what is still open, so
/// the held parts go with it.
fn whole_payment(
    root: &PaymentPosition,
    action: SimulationAction,
    held: &[crate::game::PaymentPart],
) -> Result<SimulationAction, SimulationError> {
    let SimulationActionKind::Pay(open) = &action.kind else {
        return root.payment_action(action.player, held);
    };
    if held.is_empty() {
        return Ok(action);
    }
    let mut whole = root.payment_action(action.player, held)?;
    let SimulationActionKind::Pay(selection) = &mut whole.kind else {
        return Err(SimulationError::InvalidAction);
    };
    selection.assist_player = open.assist_player;
    selection.assist_amount = open.assist_amount;
    selection.phyrexian_life = open.phyrexian_life;
    selection.triggered_mana.extend(open.triggered_mana.clone());
    add_missing(&mut selection.sources, &open.sources);
    add_missing(&mut selection.special_sources, &open.special_sources);
    add_missing(&mut selection.floating, &open.floating);
    add_missing(
        &mut selection.floating_assignments,
        &open.floating_assignments,
    );
    add_missing(&mut selection.sacrifices, &open.sacrifices);
    add_missing(&mut selection.counters, &open.counters);
    Ok(whole)
}

fn add_missing<T: Clone + PartialEq>(held: &mut Vec<T>, open: &[T]) {
    for item in open {
        if !held.contains(item) {
            held.push(item.clone());
        }
    }
}

/// What spending each offered source gives up, in the order that the host's
/// automatic payment uses (`payment_rank`). Each ability of a source is read
/// once, when the walk first offers it.
struct SourceWorth {
    ranks: SourceRanks,
    /// The activations that the host offers to this payment.
    offers: Vec<ManaAbilityActivation>,
    sources: BTreeMap<(AnalysisHandle, u32), SourceRank>,
}

impl SourceWorth {
    fn new(
        selected: &PaymentPosition,
        payer: PlayerId,
        subject: InFlightSubject,
        protected: &[ObjectId],
    ) -> Self {
        Self {
            ranks: SourceRanks::new(payer, protected),
            offers: selected
                .engine()
                .payment_mana_candidates(payer, subject, false),
            sources: BTreeMap::new(),
        }
    }

    fn learn(
        &mut self,
        position: &PaymentPosition,
        actions: &[SimulationAction],
    ) -> Result<(), SimulationError> {
        let mut context = None;
        for action in actions {
            let SimulationActionKind::PaySource {
                source,
                ordinal,
                mana,
                ..
            } = action.kind
            else {
                continue;
            };
            if self.sources.contains_key(&(source, ordinal)) {
                continue;
            }
            let context = match &context {
                Some(context) => context,
                None => context.insert(position.context()?),
            };
            let activation = ManaAbilityActivation {
                source: context.object(source)?,
                ability_ordinal: ordinal,
                mana_kind: mana,
                counters_removed: None,
                sacrifice: None,
            };
            let rank = self
                .ranks
                .source(position.engine(), &self.offers, activation);
            self.sources.insert((source, ordinal), rank);
        }
        Ok(())
    }

    /// The rank of the source that `action` spends; an action that spends no
    /// source comes first.
    fn one(&self, action: &SimulationAction) -> SourceRank {
        let SimulationActionKind::PaySource {
            source, ordinal, ..
        } = action.kind
        else {
            return SourceRank::default();
        };
        self.sources
            .get(&(source, ordinal))
            .copied()
            .unwrap_or_default()
    }

    /// The rank of the sources that these steps spend.
    fn of(&self, steps: &[SimulationAction]) -> PaymentRank {
        let mut seen = BTreeSet::new();
        PaymentRank::of(steps.iter().filter_map(|step| {
            let SimulationActionKind::PaySource {
                source, ordinal, ..
            } = step.kind
            else {
                return None;
            };
            seen.insert(source)
                .then(|| self.sources.get(&(source, ordinal)).copied())
                .flatten()
        }))
    }
}

fn own_permanents(engine: &MagicEngine, player: PlayerId) -> BTreeSet<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.controller(*object) == Some(player))
        .collect()
}

/// Execute new payment triggers through production transitions, stopping before
/// the announced spell/ability or any pre-existing stack object resolves. An
/// ambiguous replacement, prevention or target choice is left to the player.
fn settle_payment_triggers(
    mut position: PaymentPosition,
    previous: &BTreeSet<ObjectId>,
    budget: &mut Budget,
) -> Result<Option<(PaymentPosition, bool)>, SimulationError> {
    let mut assumed = false;
    for _ in 0..64 {
        if position.terminal().is_some() {
            return Ok(Some((position, assumed)));
        }
        if !position.engine().semantic_pending() {
            let stack = position.engine().stack_objects();
            let Some(top) = stack.last() else {
                return Ok(Some((position, assumed)));
            };
            if previous.contains(top) || !position.engine().state.active_object(*top).is_some_and(|object|
                matches!(&object.role, ObjectRole::StackAbility(ability) if matches!(ability.kind,
                    StackAbilityKind::Triggered { .. } | StackAbilityKind::ReflexiveTriggered { .. })))
            { return Ok(Some((position, assumed))); }
        }
        let domain = position.legal_actions(MAX_SIMULATION_ACTIONS)?;
        let action = if position.engine().semantic_pending() {
            if !domain.complete || domain.actions.len() != 1 {
                return Ok(None);
            }
            domain
                .actions
                .into_iter()
                .next()
                .expect("one forced choice")
        } else {
            let Some(pass) = domain
                .actions
                .into_iter()
                .find(|action| matches!(action.kind, SimulationActionKind::Pass))
            else {
                return Ok(None);
            };
            assumed = true;
            pass
        };
        let Some(next) = budget.step(&position, &action)? else {
            return Ok(None);
        };
        position = next;
    }
    budget.truncated = true;
    Ok(None)
}

fn remaining_opportunities(
    position: &PaymentPosition,
    player: PlayerId,
) -> Result<PaymentOpportunities, SimulationError> {
    if position.terminal().is_some() {
        return Ok(PaymentOpportunities::default());
    }
    let engine = position.engine();
    let mut subjects = Vec::new();
    for object in engine.objects_in(engine.location(ZoneKind::Hand, Some(player))) {
        if engine
            .card_definition(*object)
            .is_some_and(|definition| !engine.card_pack().is_land(definition))
        {
            subjects.push(InFlightSubject::Cast(*object));
        }
    }
    for source in own_permanents(engine, player) {
        for (ability_ordinal, ability) in engine
            .effective_activated_abilities(source)
            .ok_or(SimulationError::InvalidAction)?
        {
            let activation = AbilityActivation {
                source,
                ability_ordinal,
            };
            if engine.activation_source_can_pay(player, activation, ability) {
                subjects.push(InFlightSubject::ActivatedAbility(activation));
            }
        }
    }
    if subjects.len() > 64 {
        return Err(SimulationError::WorkBudget);
    }
    let mut affordable = 0;
    for subject in subjects {
        let mut choices = StackChoices::default();
        let minimum = super::super::variable::minimum_x(engine, subject).max(1);
        choices.variables.insert(VariableId(0), minimum.into());
        if engine
            .requirements_for_subject(subject, &choices)
            .is_some_and(|requirements| engine.subject_has_plan(player, subject, &requirements))
        {
            affordable += 1;
        }
    }
    let mut projection = crate::ViewerProjection::for_search(player, 1);
    let view = engine.project_with(&mut projection);
    let offered_now = u32::try_from(
        view.actions
            .iter()
            .filter(|action| {
                matches!(
                    action.kind,
                    VisibleActionKind::CastSpell | VisibleActionKind::ActivateAbility
                )
            })
            .count(),
    )
    .unwrap_or(u32::MAX);
    Ok(PaymentOpportunities {
        affordable,
        offered_now,
    })
}

#[cfg(test)]
mod special_tests {
    use super::*;
    use crate::state::ZoneKind;
    use crate::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome, ManaPaymentChoice};
    use vizier_core::{ActorId, ClientCommandId, MatchId};

    fn submit(
        engine: &mut MagicEngine,
        player: PlayerId,
        id: u64,
        command: MagicCommand,
    ) -> MagicOutcome {
        engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(100 + u64::from(player.0)),
                player,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            command,
        )
    }

    #[test]
    fn recipient_planner_finds_repeated_channel_payment() {
        let pack = crate::game::test_support::supported_playtest_pack();
        let channel = pack.id_for_name("Channel").expect("Channel");
        let mine = pack.id_for_name("Howling Mine").expect("Howling Mine");
        let forest = pack.id_for_name("Forest").expect("Forest");
        let card = |definition, zone| crate::PuzzleCard {
            definition,
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut cards = vec![card(channel, ZoneKind::Hand), card(mine, ZoneKind::Hand)];
        cards.extend((0..2).map(|_| card(forest, ZoneKind::Battlefield)));
        let mut engine = MagicEngine::new_puzzle(
            MatchId([163; 16]),
            [163; 32],
            pack,
            &crate::PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .expect("puzzle");
        let spell = |engine: &MagicEngine, definition| {
            *engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                .iter()
                .find(|object| engine.card_definition(**object) == Some(definition))
                .expect("spell in hand")
        };
        let channel_spell = spell(&engine, channel);
        let MagicOutcome::SuspendedPayment(payment) = submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::CastSpell {
                object: channel_spell,
            },
        ) else {
            panic!("Channel payment")
        };
        assert!(matches!(
            submit(
                &mut engine,
                PlayerId(1),
                1,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            ),
            MagicOutcome::Committed(_)
        ));
        for (player, id) in [(PlayerId(1), 2), (PlayerId(2), 3)] {
            assert!(matches!(
                submit(&mut engine, player, id, MagicCommand::PassPriority),
                MagicOutcome::Committed(_)
            ));
        }
        let mine_spell = spell(&engine, mine);
        let MagicOutcome::SuspendedPayment(_) = submit(
            &mut engine,
            PlayerId(1),
            4,
            MagicCommand::CastSpell { object: mine_spell },
        ) else {
            panic!("Mine payment")
        };
        let position = PaymentPosition::new(engine, 163, BTreeMap::new());
        let report = plan_position_with(&position, PaymentPlanningLimits::default(), |_, _, _| {})
            .expect("plan");
        let plan = report.plan.expect("Channel can pay for Mine");
        let [payment] = plan.decision.steps.as_slice() else {
            panic!("one whole payment")
        };
        let SimulationActionKind::Pay(selection) = &payment.kind else {
            panic!("Pay action")
        };
        assert_eq!(selection.special_sources.len(), 2);
        assert_eq!(selection.special_sources[0], selection.special_sources[1]);
        assert_eq!(plan.life_after, 18);
    }
}
