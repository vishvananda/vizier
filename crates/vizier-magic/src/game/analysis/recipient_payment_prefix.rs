//! Root-bound manual payment quotes. No partial command is sent to the host.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::recipient_payment::{
    materialize_position, materialize_position_with, plan_position_with_selected,
};
use super::recipient_preparation::resources;
use super::recipient_preview_projection::PreviewProjection;
use super::{
    PaymentOutcomeScope, PaymentPlanningLimits, PaymentPosition, RecipientPaymentReport,
    RecipientResourcePreview, SemanticPaymentTriggeredMana, SemanticSearchRequest,
    SemanticSelectedManaSource, SimulationAction, SimulationActionKind, SimulationError,
};
use crate::{AnalysisHandle, CardPack, MagicView, VisibleMana, VisibleManaRequirement};

pub struct RecipientPaymentPrefix {
    pub selected: RecipientPaymentPickQuote,
    /// One independent addition to the selected prefix, not a sequence.
    pub next: Vec<RecipientPaymentPick>,
    /// Typed actions enabled by this prefix rather than issued in the root.
    pub prospective: Vec<RecipientProspectiveManaPick>,
}

pub struct RecipientProspectiveManaPick {
    pub source: SemanticSelectedManaSource,
    pub quote: Result<RecipientPaymentPickQuote, SimulationError>,
}

pub struct RecipientPaymentPick {
    pub offer_id: u64,
    pub quote: Result<RecipientPaymentPickQuote, SimulationError>,
}

pub struct RecipientPaymentPickQuote {
    pub payer: vizier_core::PlayerId,
    pub after: RecipientResourcePreview,
    /// Selected floating and produced mana, after sources pay their own costs.
    /// These display totals are not a payability oracle: `remaining` is typed
    /// and calculated by production with unit restrictions intact.
    pub payment_available: VisibleMana,
    pub pool_kept: VisibleMana,
    pub remaining: Vec<VisibleManaRequirement>,
    pub additional_costs_complete: bool,
}

/// Quote a prefix of offers from this exact accepted payment decision, then
/// each independent next pick. Normalize parts as whole Pay does; effect picks
/// may repeat, while ordinary sources and individual floating offers may not.
///
/// # Errors
/// Rejects non-payment roots, foreign offers, excessive prefixes and budgets.
/// Unsupported cost choices remain explicit failures, never guessed effects.
pub fn prepare_recipient_payment_prefix(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &MagicView,
    selected: &[u64],
    limits: PaymentPlanningLimits,
) -> Result<RecipientPaymentPrefix, SimulationError> {
    prepare_recipient_payment_prefix_with_counters(
        pack,
        request,
        view,
        selected,
        &std::collections::BTreeMap::default(),
        limits,
    )
}

/// Inspect an offered payment prefix with exact counter payments keyed by offer.
///
/// # Errors
/// Rejects an unknown offer or a counter payment outside its offered interval.
pub fn prepare_recipient_payment_prefix_with_counters(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &MagicView,
    selected: &[u64],
    counters: &std::collections::BTreeMap<u64, u32>,
    limits: PaymentPlanningLimits,
) -> Result<RecipientPaymentPrefix, SimulationError> {
    prepare_recipient_payment_prefix_with_prospective(
        pack,
        request,
        view,
        selected,
        counters,
        &[],
        limits,
    )
}

/// Quote issued picks and sources that become legal during this same payment.
///
/// Prospective indexes are positions among all ordinary source activations.
///
/// # Errors
/// Rejects an unbound source, invalid position, illegal prefix or exceeded
/// payment-planning bound.
pub fn prepare_recipient_payment_prefix_with_prospective(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &MagicView,
    selected: &[u64],
    counters: &std::collections::BTreeMap<u64, u32>,
    prospective: &[(u32, SemanticSelectedManaSource)],
    limits: PaymentPlanningLimits,
) -> Result<RecipientPaymentPrefix, SimulationError> {
    let payment = view
        .payment
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if !request.prefix.is_empty()
        || payment.authority != view.viewer
        || request.graph.viewer != view.viewer
        || selected.len().saturating_add(prospective.len()) > 32
        || payment.sources.len() + payment.floating.len() + payment.sacrifices.len() > 1024
    {
        return Err(SimulationError::InvalidAction);
    }
    // Reject foreign or repeated ordinary picks even if an opaque card keeps
    // the recipient cost root from materializing.
    let mut actions = selections_with_counters(view, selected, counters)?;
    let mut projection = PreviewProjection::new(view);
    let (position, _) = materialize_position_with(pack, request, limits, |position| {
        projection.observe(position)
    })?;
    super::recipient_payment::validate_cost_queries(&position, limits.outcome_scope)?;
    let source_index = prospective_sources::insert(&position, view, &mut actions, prospective)?;
    let mut text_cache = vizier_content_magic::RulesTextCache::default();
    let staged = stage(&position, &actions)?;
    let unlocked = prospective_sources::after_prefix(&position, &staged, view)?;
    let chosen = quote_staged(staged, projection.fork()?, &mut text_cache)?;
    let mut next = Vec::new();
    for id in payment
        .sources
        .iter()
        .map(|offer| offer.id)
        .chain(payment.floating.iter().map(|offer| offer.id))
        .chain(payment.sacrifices.iter().map(|offer| offer.id))
    {
        if limits
            .deadline
            .is_some_and(crate::bot_search::Deadline::passed)
        {
            return Err(SimulationError::WorkBudget);
        }
        let mut prefix = selected.to_vec();
        prefix.push(id);
        let quote = if prefix.len() + prospective.len() > 32 {
            Err(SimulationError::WorkBudget)
        } else {
            selections_with_counters(view, &prefix, counters).and_then(|mut actions| {
                prospective_sources::insert(&position, view, &mut actions, prospective)?;
                quote(&position, &actions, projection.fork()?, &mut text_cache)
            })
        };
        next.push(RecipientPaymentPick {
            offer_id: id,
            quote,
        });
    }
    let mut drafts = Vec::new();
    let mut extended = actions;
    for source in unlocked {
        if limits
            .deadline
            .is_some_and(crate::bot_search::Deadline::passed)
        {
            return Err(SimulationError::WorkBudget);
        }
        let quote = if extended.len() == 32 {
            Err(SimulationError::WorkBudget)
        } else {
            extended.insert(
                source_index,
                prospective_sources::action(view.viewer, source),
            );
            let result = quote(&position, &extended, projection.fork()?, &mut text_cache);
            extended.remove(source_index);
            result
        };
        drafts.push(RecipientProspectiveManaPick { source, quote });
    }
    Ok(RecipientPaymentPrefix {
        selected: chosen,
        next,
        prospective: drafts,
    })
}

#[path = "recipient_payment_prospective_sources.rs"]
mod prospective_sources;

/// Extend the payer's exact root-bound picks into one complete payment.
/// Source order and repeated effect picks remain mandatory; search may add
/// resources but cannot substitute or discard a selected cost.
///
/// # Errors
/// Rejects foreign picks, missing additional costs and unsupported roots.
pub fn plan_recipient_payment_with_picks(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &MagicView,
    selected: &[u64],
    limits: PaymentPlanningLimits,
) -> Result<RecipientPaymentReport, SimulationError> {
    plan_recipient_payment_with_triggered_mana(
        pack,
        request,
        view,
        selected,
        &std::collections::BTreeMap::default(),
        limits,
    )
}

/// Extend a prefix of payment offers with exact triggered mana elections for
/// its selected mana sources. Omitted elections use the source's defaults.
///
/// # Errors
/// Rejects invalid picks and elections, missing additional costs, and unsupported roots.
pub fn plan_recipient_payment_with_triggered_mana(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &MagicView,
    selected: &[u64],
    triggered_mana: &SemanticPaymentTriggeredMana,
    limits: PaymentPlanningLimits,
) -> Result<RecipientPaymentReport, SimulationError> {
    plan_recipient_payment_with_mana_choices(
        pack,
        request,
        view,
        selected,
        triggered_mana,
        &std::collections::BTreeMap::default(),
        limits,
    )
}

/// Complete an offered prefix with the named triggered mana and counter payments.
///
/// # Errors
/// Rejects invalid picks, missing costs, and unsupported roots.
pub fn plan_recipient_payment_with_mana_choices(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &MagicView,
    selected: &[u64],
    triggered_mana: &SemanticPaymentTriggeredMana,
    counters: &std::collections::BTreeMap<u64, u32>,
    limits: PaymentPlanningLimits,
) -> Result<RecipientPaymentReport, SimulationError> {
    plan_recipient_payment_with_draft(
        pack,
        request,
        view,
        RecipientPaymentDraft {
            issued: selected,
            counters,
            prospective: &[],
        },
        triggered_mana,
        limits,
    )
}

#[derive(Clone, Copy)]
pub struct RecipientPaymentDraft<'a> {
    pub issued: &'a [u64],
    pub counters: &'a std::collections::BTreeMap<u64, u32>,
    pub prospective: &'a [(u32, SemanticSelectedManaSource)],
}

/// Complete a draft without changing issued or prospective sources already chosen.
///
/// # Errors
/// Rejects unbound or illegal source orders, malformed picks and unsupported roots.
pub fn plan_recipient_payment_with_draft(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &MagicView,
    draft: RecipientPaymentDraft<'_>,
    triggered_mana: &SemanticPaymentTriggeredMana,
    limits: PaymentPlanningLimits,
) -> Result<RecipientPaymentReport, SimulationError> {
    let payment = view
        .payment
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if !request.prefix.is_empty()
        || payment.authority != view.viewer
        || request.graph.viewer != view.viewer
        || draft.issued.len().saturating_add(draft.prospective.len()) > 32
    {
        return Err(SimulationError::InvalidAction);
    }
    let mut actions = selections_with_counters(view, draft.issued, draft.counters)?;
    let (root, limits) = materialize_position(pack, request, limits)?;
    super::recipient_payment::validate_cost_queries(&root, limits.outcome_scope)?;
    prospective_sources::insert(&root, view, &mut actions, draft.prospective)?;
    let mut pending = triggered_mana.clone();
    for action in &mut actions {
        if let SimulationActionKind::PaySource {
            source, accepted, ..
        } = &mut action.kind
        {
            *accepted = pending.remove(source);
        }
    }
    if !pending.is_empty() {
        return Err(SimulationError::InvalidAction);
    }
    let mut staged = stage(&root, &actions)?;
    // Automatic payment takes the counters that the rules leave no choice
    // about, as the engine's own automatic payment does.
    let forced = forced_counter_actions(&root, &staged, view)?;
    if !forced.is_empty() {
        actions.splice(0..0, forced);
        staged = stage(&root, &actions)?;
    }
    plan_position_with_selected(&root, &staged, &actions, limits, |_, _, _| {})
}

/// The offered counter removals that complete the staged payment without a
/// choice (CR 601.2h).
fn forced_counter_actions(
    root: &PaymentPosition,
    staged: &PaymentPosition,
    view: &MagicView,
) -> Result<Vec<SimulationAction>, SimulationError> {
    let engine = staged.engine();
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(Vec::new());
    };
    let crate::game::in_flight::InFlightStage::Payment(choices) = &cursor.stage else {
        return Ok(Vec::new());
    };
    let forced = engine.forced_counter_picks(staged.payer(), cursor.subject, choices);
    if forced.is_empty() {
        return Ok(Vec::new());
    }
    let mut offered = std::collections::BTreeMap::new();
    for offer in view.payment.iter().flat_map(|payment| &payment.sacrifices) {
        if offer.counter.is_none() {
            continue;
        }
        for action in
            selections_with_counters(view, &[offer.id], &std::collections::BTreeMap::default())?
        {
            let crate::game::PaymentPart::Counter(pick) = root.payment_part(&action)? else {
                return Err(SimulationError::InvalidAction);
            };
            offered.insert(pick, action);
        }
    }
    forced
        .iter()
        .map(|pick| {
            offered
                .get(pick)
                .cloned()
                .ok_or(SimulationError::InvalidAction)
        })
        .collect()
}

/// Quote this payer's explicit life election on its opened payment. The
/// returned source and floating selections are bound to the same recipient root.
///
/// # Errors
/// Rejects foreign roots or offers, cost queries requiring private facts, and
/// exhausted payment bounds.
pub fn quote_recipient_phyrexian_payment(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &MagicView,
    sources: &[u64],
    life: u32,
    limits: PaymentPlanningLimits,
) -> Result<Option<super::SimulationPaymentSelection>, SimulationError> {
    let payment = view
        .payment
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if life == 0
        || !request.prefix.is_empty()
        || payment.authority != view.viewer
        || request.graph.viewer != view.viewer
        || sources.len() > 32
        || !sources
            .iter()
            .all(|id| payment.sources.iter().any(|offer| offer.id == *id))
    {
        return Err(SimulationError::InvalidAction);
    }
    let actions = selections(view, sources)?;
    let (root, _) = materialize_position(pack, request, limits)?;
    super::recipient_payment::validate_cost_queries(&root, limits.outcome_scope)?;
    let staged = stage(&root, &actions)?;
    let context = staged.context()?;
    Ok(context
        .phyrexian_payment
        .iter()
        .find(|selection| selection.assist_amount.is_none() && selection.phyrexian_life == life)
        .cloned())
}

/// Check a cumulative mana-and-life payment using only the current floating
/// pool. This does not elect a payment or evaluate its continuation.
///
/// # Errors
/// Rejects foreign or unproved recipient roots and invalid payment cursors.
pub fn recipient_cumulative_payment_available(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &MagicView,
    limits: PaymentPlanningLimits,
) -> Result<Option<bool>, SimulationError> {
    use crate::game::{
        in_flight::{InFlightStage, InFlightSubject},
        life_paid_mana,
    };
    let graph = request.graph;
    if graph.viewer != view.viewer
        || !request.prefix.is_empty()
        || view
            .payment
            .as_ref()
            .is_none_or(|payment| payment.authority != view.viewer)
    {
        return Ok(None);
    }
    let Some(pending) = graph.pending_payment.as_ref() else {
        return Ok(None);
    };
    let crate::SemanticPendingSubject::ResolutionAbility(ability) = pending.subject else {
        return Ok(None);
    };
    let Some(triggered) = graph
        .stack
        .iter()
        .find(|row| row.object == ability)
        .and_then(|row| row.references.triggered.as_ref())
    else {
        return Ok(None);
    };
    if !pack
        .catalog()
        .ability(triggered.definition)
        .and_then(|ability| ability.resolution_payment.as_ref())
        .is_some_and(|payment| {
            matches!(
                payment.cost,
                vizier_content_magic::ResolutionPaymentCost::PerSourceCounterAndLife { .. }
            )
        })
    {
        return Ok(None);
    }
    let limits = PaymentPlanningLimits {
        outcome_scope: PaymentOutcomeScope::CostBoundary,
        ..limits
    };
    let (root, _) = materialize_position(pack, request, limits)?;
    super::recipient_payment::validate_cost_queries(&root, PaymentOutcomeScope::CostBoundary)?;
    let engine = root.engine();
    let cursor = engine
        .in_flight
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    let (InFlightSubject::ResolutionAbility(object), InFlightStage::Payment(choices)) =
        (cursor.subject, &cursor.stage)
    else {
        return Err(SimulationError::InvalidAction);
    };
    let life = life_paid_mana::cumulative_life_cost(engine, object, choices)
        .map_err(|_| SimulationError::InvalidAction)?
        .ok_or(SimulationError::InvalidAction)?;
    let affordable = engine
        .payment_possible_with_all_floating()
        .ok_or(SimulationError::InvalidAction)?;
    Ok(Some(
        affordable
            && life_paid_mana::can_pay_life(engine.rules_query(), cursor.decision_player, life),
    ))
}

/// How a mana-only resolution cost can be paid with these sources and the
/// currently available floating mana, without activating any other source.
pub struct RecipientResolutionManaPayment {
    pub floating: Vec<u32>,
    pub spent: Vec<(crate::state::ManaKind, i64)>,
}

/// Use the production cost calculation on a recipient position. An unpaid
/// prefix returns `None`. Keep this scope at the cost boundary, before
/// performing the card's continuation or discovering any private information.
///
/// # Errors
/// Rejects foreign picks, unsupported costs and bounded work exhaustion.
pub fn quote_recipient_resolution_mana_payment(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &MagicView,
    sources: &[u64],
    limits: PaymentPlanningLimits,
) -> Result<Option<RecipientResolutionManaPayment>, SimulationError> {
    let payment = view
        .payment
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if !request.prefix.is_empty()
        || payment.authority != view.viewer
        || request.graph.viewer != view.viewer
        || sources.len() > 32
        || payment.sources.len() + payment.floating.len() > 1024
        || !sources
            .iter()
            .all(|id| payment.sources.iter().any(|offer| offer.id == *id))
    {
        return Err(SimulationError::InvalidAction);
    }
    let limits = PaymentPlanningLimits {
        outcome_scope: PaymentOutcomeScope::CostBoundary,
        ..limits
    };
    if limits
        .deadline
        .is_some_and(crate::bot_search::Deadline::passed)
    {
        return Err(SimulationError::WorkBudget);
    }
    let actions = selections(view, sources)?;
    let (root, limits) = materialize_position(pack, request, limits)?;
    super::recipient_payment::validate_cost_queries(&root, PaymentOutcomeScope::CostBoundary)?;
    if !root.engine().has_mana_only_resolution_payment() {
        crate::fault_capture::note_subject(|| "resolution payment is not mana-only".to_owned());
        return Err(SimulationError::InvalidAction);
    }
    let (position, floating) = stage(&root, &actions)?.staged_auto_floating();
    let has_unpaid_mana = |position: &PaymentPosition| {
        super::recipient_payment::validate_cost_queries(
            position,
            PaymentOutcomeScope::CostBoundary,
        )?;
        position
            .engine()
            .pending_payment_requirements()
            .map(|(_, remaining)| !remaining.is_empty())
            .ok_or_else(|| {
                crate::fault_capture::note_subject(|| {
                    "resolution requirements unavailable".to_owned()
                });
                SimulationError::InvalidAction
            })
    };
    if has_unpaid_mana(&position)? {
        // Use the whole pool as a bound. Excess and wrong-colored mana
        // cannot all be selected in a single legal payment.
        if position
            .engine()
            .payment_possible_with_all_floating()
            .ok_or(SimulationError::InvalidAction)?
        {
            return Err(SimulationError::IncompleteKnowledge);
        }
        return Ok(None);
    }
    let work = limits
        .work_per_transition
        .min(u32::try_from(limits.max_rules_work).unwrap_or(u32::MAX));
    let (_, _, record) = position.engine().preview_paid_resolution_mana_costs(work)?;
    let spent = record
        .payments
        .into_iter()
        .map(|line| (line.kind, line.amount.get()))
        .collect();
    Ok(Some(RecipientResolutionManaPayment { floating, spent }))
}

fn selections(view: &MagicView, ids: &[u64]) -> Result<Vec<SimulationAction>, SimulationError> {
    selections_with_counters(view, ids, &std::collections::BTreeMap::default())
}

fn selections_with_counters(
    view: &MagicView,
    ids: &[u64],
    counters: &std::collections::BTreeMap<u64, u32>,
) -> Result<Vec<SimulationAction>, SimulationError> {
    let payment = view
        .payment
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if !counters.iter().all(|(&id, &count)| {
        ids.contains(&id)
            && payment.sources.iter().any(|offer| {
                offer.id == id
                    && offer
                        .counter_payment_limit
                        .is_some_and(|limit| count <= limit)
            })
    }) {
        return Err(SimulationError::InvalidAction);
    }
    let mut actions = Vec::with_capacity(ids.len());
    let mut seen = std::collections::BTreeSet::new();
    for id in ids {
        let kind = if let Some(offer) = payment.sources.iter().find(|offer| offer.id == *id) {
            if let Some(effect) = offer.effect_handle {
                SimulationActionKind::PaySpecial(effect)
            } else {
                if !seen.insert(*id) {
                    return Err(SimulationError::InvalidAction);
                }
                SimulationActionKind::PaySource {
                    source: AnalysisHandle(offer.source.ok_or(SimulationError::InvalidAction)?),
                    ordinal: offer.ability_ordinal,
                    mana: offer.mana_kind,
                    sacrifice: offer.sacrifice.map(AnalysisHandle),
                    counters_removed: counters
                        .get(id)
                        .copied()
                        .or_else(|| offer.counter_quote(&payment.remaining)),
                    accepted: None,
                }
            }
        } else if let Some(offer) = payment.floating.iter().find(|offer| offer.id == *id) {
            if !seen.insert(*id) {
                return Err(SimulationError::InvalidAction);
            }
            SimulationActionKind::SpendFloating(offer.unit)
        } else if let Some(offer) = payment.sacrifices.iter().find(|offer| offer.id == *id) {
            // Each staged production cost validates eligibility. A behold
            // witness may also satisfy a separate sacrifice cost.
            let object = AnalysisHandle(offer.object);
            match offer.counter {
                Some(kind) => {
                    SimulationActionKind::RemoveCounterForPayment(super::SemanticCounterOffer {
                        object,
                        kind,
                    })
                }
                None => SimulationActionKind::SacrificeForPayment(object),
            }
        } else {
            return Err(SimulationError::InvalidAction);
        };
        actions.push(SimulationAction {
            player: view.viewer,
            kind,
        });
    }
    // Stable sort preserves ordinary/effect order within their families.
    actions.sort_by_key(|action| match action.kind {
        SimulationActionKind::SacrificeForPayment(_)
        | SimulationActionKind::RemoveCounterForPayment(_) => 0,
        SimulationActionKind::PaySpecial(_) => 1,
        SimulationActionKind::PaySource { .. } => 2,
        SimulationActionKind::SpendFloating(_) => 3,
        SimulationActionKind::ChooseStartingPlayer { .. }
        | SimulationActionKind::Keep
        | SimulationActionKind::Mulligan
        | SimulationActionKind::PlayLand(_)
        | SimulationActionKind::Cast(_)
        | SimulationActionKind::PlayBackFace(_)
        | SimulationActionKind::Attack { .. }
        | SimulationActionKind::Block(_)
        | SimulationActionKind::Damage(_)
        | SimulationActionKind::SelectCards(_)
        | SimulationActionKind::ChooseDiscardPlacement(_)
        | SimulationActionKind::ActivateSpecialMana(_)
        | SimulationActionKind::CommitPayment
        | SimulationActionKind::CancelPayment
        | SimulationActionKind::PayAlternativeLife
        | SimulationActionKind::Replicate(_)
        | SimulationActionKind::Kick
        | SimulationActionKind::KickSecond
        | SimulationActionKind::Buyback
        | SimulationActionKind::Splice { .. }
        | SimulationActionKind::Pay(_)
        | SimulationActionKind::ActivateMana { .. }
        | SimulationActionKind::ActivateAbility { .. }
        | SimulationActionKind::ChooseTarget(_)
        | SimulationActionKind::ChooseTargets(_)
        | SimulationActionKind::CancelTarget
        | SimulationActionKind::ChooseVariables(_)
        | SimulationActionKind::ChooseModes(_)
        | SimulationActionKind::ChooseObject(_)
        | SimulationActionKind::ChooseProliferate { .. }
        | SimulationActionKind::ChooseComponent(_)
        | SimulationActionKind::ChooseManaAbility { .. }
        | SimulationActionKind::ChooseTappedState { .. }
        | SimulationActionKind::ChooseBasicLandType(_)
        | SimulationActionKind::ChooseBoolean(_)
        | SimulationActionKind::ChooseScalar(_)
        | SimulationActionKind::ChooseTextWord { .. }
        | SimulationActionKind::ChooseDamageInterception(_)
        | SimulationActionKind::ChooseReplacement(_)
        | SimulationActionKind::OrderTriggers(_)
        | SimulationActionKind::CancelChoice
        | SimulationActionKind::Teamwork
        | SimulationActionKind::Bargain
        | SimulationActionKind::ChooseVenture(_)
        | SimulationActionKind::Pass => unreachable!("only payment parts"),
    });
    Ok(actions)
}

fn quote(
    root: &PaymentPosition,
    actions: &[SimulationAction],
    projection: crate::ViewerProjection,
    text_cache: &mut vizier_content_magic::RulesTextCache,
) -> Result<RecipientPaymentPickQuote, SimulationError> {
    quote_staged(stage(root, actions)?, projection, text_cache)
}

fn quote_staged(
    mut staged: PaymentPosition,
    projection: crate::ViewerProjection,
    text_cache: &mut vizier_content_magic::RulesTextCache,
) -> Result<RecipientPaymentPickQuote, SimulationError> {
    let payer = staged
        .engine()
        .pending_payment()
        .ok_or(SimulationError::InvalidAction)?
        .player;
    staged
        .engine()
        .validate_recipient_payment_mana_queries(payer)?;
    let engine = staged.engine_mut();
    let preview = engine.preview_payment_costs()?;
    let unlimited = engine
        .player(payer)
        .ok_or(SimulationError::InvalidAction)?
        .unlimited_mana;
    let payment_available = crate::game::projection::project_mana(&preview.available, unlimited);
    let pool_kept = crate::game::projection::project_mana(&preview.kept, unlimited);
    engine.state = preview.state;
    // A cost preview is not a new decision; projecting its old cursor would
    // incorrectly validate the original fence against the hypothetical state.
    engine.in_flight = None;
    Ok(RecipientPaymentPickQuote {
        payer,
        after: resources(&staged, projection, text_cache)?,
        payment_available,
        pool_kept,
        remaining: preview.remaining,
        additional_costs_complete: preview.additional_costs_complete,
    })
}

fn stage(
    root: &PaymentPosition,
    actions: &[SimulationAction],
) -> Result<PaymentPosition, SimulationError> {
    let mut engine = (*root.engine()).clone();
    let mut floating = Vec::new();
    for action in actions {
        // All identities bind against the accepted root, not a second UI view.
        let part = root.payment_part(action)?;
        if let crate::PaymentPart::Floating(unit) = part {
            floating.push(unit);
        } else {
            engine.stage_payment(part).map_err(|error| {
                crate::fault_capture::note_subject(|| format!("staging payment: {error:?}"));
                SimulationError::InvalidAction
            })?;
        }
    }
    // Validate the floating choice whole, just as the production Pay answer.
    engine
        .choose_floating_with(&floating, &[])
        .map_err(|error| {
            crate::fault_capture::note_subject(|| format!("staging floating mana: {error:?}"));
            SimulationError::InvalidAction
        })?;
    Ok(PaymentPosition::new(
        engine,
        root.hypothesis_id(),
        (*root.root_bindings()).clone(),
    ))
}
