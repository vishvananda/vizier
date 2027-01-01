//! Prefer payments that preserve affordable follow-up spells and abilities.
//!
//! This is a bounded, one-action affordability query, not a rollout of spell
//! effects or future turns. It uses the production cost and mana search owners.

use std::collections::{BTreeMap, BTreeSet};

use vizier_core::ObjectId;

use super::super::{AbilityActivation, in_flight::InFlightSubject, mana};
use super::{
    ManaAbilityActivation, ManaRequirement, ManaUnit, PaymentOption, PaymentPlanSearch, PlanRequest,
};
use crate::state::{PaymentRecord, StackChoices, VariableId, ZoneKind};

const MAX_OPPORTUNITIES: usize = 64;
const MAX_PLANS: usize = 128;
const SEARCH_NODES: usize = 16_384;

struct Opportunity {
    subject: InFlightSubject,
    requirements: Vec<ManaRequirement>,
    spend_kind: mana::ManaSpendKind,
    permissions: mana::ManaSpendPermissions,
    available: Vec<PaymentOption>,
    required_tap_state: Option<bool>,
}

pub(super) fn scores(
    request: &PlanRequest<'_>,
    candidates: &[(Vec<ManaAbilityActivation>, PaymentRecord)],
) -> Option<Vec<usize>> {
    if candidates.len() < 2
        || request.unlimited_mana.every_kind
        || request
            .available
            .iter()
            .copied()
            .any(|source| super::super::payment::sources::needs_count(request.engine, source))
    {
        return None;
    }
    let opportunities = opportunities(request)?;
    if opportunities.is_empty() {
        return None;
    }
    let classes = source_classes(request)?;
    let mut distinct: Vec<DistinctPlan> = Vec::new();
    let mut indexes = Vec::new();
    for (index, (plan, _)) in candidates.iter().enumerate() {
        let remaining = remaining_pool(request, plan)?;
        let mut activations = plan
            .iter()
            .map(|activation| {
                Some((
                    classes
                        .iter()
                        .find(|(source, _)| *source == activation.source)?
                        .1,
                    activation.ability_ordinal,
                    activation.mana_kind,
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        activations.sort_unstable();
        let key = (activations, super::pool_signature(&remaining));
        if let Some(found) = distinct.iter().position(|entry| entry.key == key) {
            let previous = &candidates[distinct[found].representative].0;
            if super::plan_preference(request, plan) < super::plan_preference(request, previous) {
                distinct[found].representative = index;
                distinct[found].remaining = remaining;
            }
            indexes.push(found);
        } else {
            if distinct.len() == MAX_PLANS {
                return None;
            }
            indexes.push(distinct.len());
            distinct.push(DistinctPlan {
                key,
                representative: index,
                remaining,
            });
        }
    }
    let mut budget = SEARCH_NODES;
    let scores = distinct
        .iter()
        .map(|entry| {
            score(
                request,
                &opportunities,
                &candidates[entry.representative].0,
                &entry.remaining,
                &mut budget,
            )
        })
        .collect::<Option<Vec<_>>>()?;
    Some(indexes.into_iter().map(|index| scores[index]).collect())
}

type PlanKey = (
    Vec<(usize, u32, Option<crate::state::ManaPick>)>,
    Vec<super::ProducedUnitSignature>,
);

struct DistinctPlan {
    key: PlanKey,
    representative: usize,
    remaining: Vec<ManaUnit>,
}

fn source_classes(request: &PlanRequest<'_>) -> Option<Vec<(ObjectId, usize)>> {
    let mut signatures = Vec::new();
    let sources = request
        .available
        .iter()
        .chain(request.selected)
        .map(|activation| activation.source)
        .collect::<BTreeSet<_>>();
    sources
        .into_iter()
        .map(|source| {
            let options = request
                .available
                .iter()
                .chain(request.selected)
                .filter(|activation| activation.source == source)
                .map(|activation| {
                    let life_cost = request.engine.mana_source_life_cost(*activation);
                    let requirements = request
                        .engine
                        .mana_activation_requirements_with_static_cost_sources(
                            *activation,
                            request.static_cost_sources,
                        )?;
                    let spend_kind = if requirements.is_empty() {
                        mana::ManaSpendKind::Other
                    } else {
                        request
                            .engine
                            .mana_spend_kind_for_activation_source(activation.source)
                    };
                    Some(PaymentOption {
                        life_loss: life_cost.into(),
                        life_cost,
                        activation: *activation,
                        spend_kind,
                        requirements,
                        produced: request.engine.mana_units_for(request.player, *activation)?,
                        times: 1,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            let signature = super::source_capability_signature(request, source, &options)?;
            let class = signatures
                .iter()
                .position(|existing| *existing == signature)
                .unwrap_or_else(|| {
                    let index = signatures.len();
                    signatures.push(signature);
                    index
                });
            Some((source, class))
        })
        .collect()
}

#[derive(Default)]
struct SymbolPayments {
    tap_states: BTreeMap<ObjectId, bool>,
    used_stun: BTreeSet<ObjectId>,
}

impl SymbolPayments {
    fn observe(
        &mut self,
        request: &PlanRequest<'_>,
        source: ObjectId,
        cost: &vizier_content_magic::ActivationDefinition,
    ) {
        let Some(tapped) = cost.source_symbol_tap_state() else {
            return;
        };
        if !tapped {
            let count = crate::game::counter_replacement::count(
                request.engine.rules_query(),
                source,
                vizier_content_magic::CounterKind::Stun,
            )
            .get();
            // The ordered source plan pays each source once, and the
            // announced outer activation can pay that source once more.
            if count > i64::from(self.used_stun.contains(&source)) {
                self.used_stun.insert(source);
                return;
            }
        }
        self.tap_states.insert(source, tapped);
    }

    fn permits(&self, source: ObjectId, required: Option<bool>) -> bool {
        self.tap_states
            .get(&source)
            .copied()
            .zip(required)
            .is_none_or(|(tapped, required)| tapped == required)
    }
}

fn score(
    request: &PlanRequest<'_>,
    opportunities: &[Opportunity],
    plan: &[ManaAbilityActivation],
    remaining: &[ManaUnit],
    budget: &mut usize,
) -> Option<usize> {
    let mut consumed = BTreeSet::new();
    let mut symbols = SymbolPayments::default();
    for activation in plan {
        let cost = request
            .engine
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)?
            .activation
            .as_ref()?;
        if cost.source_disposition.leaves_battlefield() {
            consumed.insert(activation.source);
        }
        symbols.observe(request, activation.source, cost);
    }
    if let InFlightSubject::ActivatedAbility(activation) = request.subject {
        let cost = request
            .engine
            .ability_for_subject(request.subject)?
            .activation
            .as_ref()?;
        symbols.observe(request, activation.source, cost);
        if cost.source_disposition.leaves_battlefield() {
            consumed.insert(activation.source);
        }
    }
    let life = request
        .engine
        .life_after_mana_sources(request.player, plan)?;
    let mut score = 0;
    for opportunity in opportunities {
        if let InFlightSubject::ActivatedAbility(activation) = opportunity.subject
            && (consumed.contains(&activation.source)
                || !symbols.permits(activation.source, opportunity.required_tap_state))
        {
            continue;
        }
        let available = opportunity
            .available
            .iter()
            .filter(|option| {
                !consumed.contains(&option.activation.source)
                    && request
                        .engine
                        .effective_mana_ability_definition(
                            option.activation.source,
                            option.activation.ability_ordinal,
                        )
                        .and_then(|ability| ability.activation.as_ref())
                        .is_some_and(|cost| {
                            symbols.permits(
                                option.activation.source,
                                cost.source_symbol_tap_state().map(|after| !after),
                            ) && (matches!(
                                cost.tracking,
                                vizier_content_magic::ActivationTracking::None
                            ) || !plan.iter().any(|activation| {
                                activation.source == option.activation.source
                                    && activation.ability_ordinal
                                        == option.activation.ability_ordinal
                            }))
                        })
            })
            .cloned()
            .collect();
        if can_pay(request, opportunity, available, remaining, life, budget)? {
            score += 1;
        }
    }
    Some(score)
}

fn opportunities(request: &PlanRequest<'_>) -> Option<Vec<Opportunity>> {
    let engine = request.engine;
    let mut result = Vec::new();
    for object in engine.objects_in(engine.location(ZoneKind::Hand, Some(request.player))) {
        let subject = InFlightSubject::Cast(*object);
        if subject == request.subject || engine.pack.is_land(engine.card_definition(*object)?) {
            continue;
        }
        push_opportunity(request, &mut result, subject, None)?;
    }
    for source in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        // The planner may inspect its player's hand and their permanents only.
        if engine.controller(*source) != Some(request.player) {
            continue;
        }
        for (ability_ordinal, ability) in engine.effective_activated_abilities(*source)? {
            let activation = AbilityActivation {
                source: *source,
                ability_ordinal,
            };
            let subject = InFlightSubject::ActivatedAbility(activation);
            let cost = ability.activation.as_ref()?;
            if !engine.activation_source_can_pay(request.player, activation, ability)
                || subject == request.subject
                    && !matches!(
                        cost.tracking,
                        vizier_content_magic::ActivationTracking::None
                    )
            {
                continue;
            }
            push_opportunity(
                request,
                &mut result,
                subject,
                cost.source_symbol_tap_state().map(|after| !after),
            )?;
        }
    }
    Some(result)
}

fn push_opportunity(
    request: &PlanRequest<'_>,
    result: &mut Vec<Opportunity>,
    subject: InFlightSubject,
    required_tap_state: Option<bool>,
) -> Option<()> {
    if result.len() == MAX_OPPORTUNITIES {
        return None;
    }
    let engine = request.engine;
    // Keep X spells as opportunities at a useful minimum of one. The rule's
    // own minimum may be higher. Do not call payable_variable_range here: it
    // asks this planner for a payment, which would recurse into scoring.
    let mut choices = StackChoices::default();
    let minimum_x = super::super::variable::minimum_x(engine, subject).max(1);
    choices.variables.insert(VariableId(0), minimum_x.into());
    let Some(requirements) = engine.requirements_for_subject(subject, &choices) else {
        return Some(());
    };
    let available = engine
        .available_mana_abilities_for_subject(request.player, subject)
        .into_iter()
        .filter_map(|activation| {
            let requirements = engine.mana_activation_requirements_with_static_cost_sources(
                activation,
                request.static_cost_sources,
            )?;
            let spend_kind = if requirements.is_empty() {
                mana::ManaSpendKind::Other
            } else {
                engine.mana_spend_kind_for_activation_source(activation.source)
            };
            Some(PaymentOption {
                life_loss: 0,
                life_cost: engine.mana_source_life_cost(activation),
                activation,
                spend_kind,
                requirements,
                produced: engine.mana_units_for(request.player, activation)?,
                times: 1,
            })
        })
        .collect();
    result.push(Opportunity {
        subject,
        requirements,
        spend_kind: engine.mana_spend_kind_for_subject(subject),
        permissions: engine.mana_spend_permissions_for_subject(request.player, subject),
        available,
        required_tap_state,
    });
    Some(())
}

fn remaining_pool(
    request: &PlanRequest<'_>,
    plan: &[ManaAbilityActivation],
) -> Option<Vec<ManaUnit>> {
    // The base pool already includes manually selected activations.
    let mut pool = request.base_pool.to_vec();
    for activation in plan
        .iter()
        .filter(|activation| !request.selected.contains(activation))
    {
        let requirements = request
            .engine
            .mana_activation_requirements_with_static_cost_sources(
                *activation,
                request.static_cost_sources,
            )?;
        if !requirements.is_empty() {
            pool = mana::spend_mana(
                &pool,
                &requirements,
                &request
                    .engine
                    .mana_spend_kind_for_activation_source(activation.source),
                request.activation_permissions,
                request.unlimited_mana,
            )?
            .remaining;
        }
        pool.extend(request.engine.mana_units_for(request.player, *activation)?);
    }
    Some(
        mana::spend_mana(
            &pool,
            request.requirements,
            &request.spend_kind,
            request.permissions,
            request.unlimited_mana,
        )?
        .remaining,
    )
}

fn can_pay(
    request: &PlanRequest<'_>,
    opportunity: &Opportunity,
    available: Vec<PaymentOption>,
    pool: &[ManaUnit],
    life: i64,
    budget: &mut usize,
) -> Option<bool> {
    let sources = available
        .iter()
        .map(|option| option.activation.source)
        .collect::<BTreeSet<ObjectId>>()
        .into_iter()
        .collect::<Vec<_>>();
    if sources.len() > 32 {
        return None;
    }
    // The score keeps its node budget over every order.
    let mut search = PaymentPlanSearch {
        symmetry: None,
        life_loss_ceiling: u64::MAX,
        life_budget: available
            .iter()
            .any(|option| option.life_cost != 0)
            .then_some(u64::try_from(life).unwrap_or_default()),
        order_sensitive: available
            .iter()
            .any(|option| !option.requirements.is_empty()),
        counted: None,
        available,
        sources,
        requirements: &opportunity.requirements,
        spend_kind: opportunity.spend_kind.clone(),
        unlimited_mana: request.unlimited_mana,
        permissions: &opportunity.permissions,
        activation_permissions: request.activation_permissions,
        selected: &[],
        required_taps: &[],
        visit_limit: Some(*budget),
        visited: 0,
        candidates: Vec::new(),
        stop_after_first: true,
    };
    for count in 0..=search.sources.len() {
        if !search.collect(count, pool) {
            return None;
        }
        if !search.candidates.is_empty() {
            *budget = budget.checked_sub(search.visited)?;
            return Some(true);
        }
    }
    *budget = budget.checked_sub(search.visited)?;
    Some(false)
}
