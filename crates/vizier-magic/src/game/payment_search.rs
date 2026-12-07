use std::collections::BTreeSet;

use super::{MagicEngine, ManaAbilityActivation};
use crate::state::{
    ManaExpiry, ManaKind, ManaRequirement, ManaRestrictionId, ManaRiderId, ManaUnit,
};
use vizier_core::ObjectId;

#[path = "payment_search_capacity.rs"]
mod capacity;
#[path = "payment_search_damage.rs"]
mod damage;
#[path = "payment_search_groups.rs"]
mod groups;
#[path = "payment_search_opportunities.rs"]
mod opportunities;
#[path = "payment_search_optimized.rs"]
mod optimized;

#[derive(Clone)]
pub(super) struct PlanRequest<'a> {
    pub(super) engine: &'a MagicEngine,
    pub(super) player: vizier_core::PlayerId,
    pub(super) subject: super::in_flight::InFlightSubject,
    pub(super) available: &'a [ManaAbilityActivation],
    pub(super) requirements: &'a [ManaRequirement],
    pub(super) spend_kind: super::mana::ManaSpendKind,
    pub(super) unlimited_mana: super::mana::UnlimitedMana,
    pub(super) permissions: &'a super::mana::ManaSpendPermissions,
    pub(super) activation_permissions: &'a super::mana::ManaSpendPermissions,
    pub(super) selected: &'a [ManaAbilityActivation],
    pub(super) base_pool: &'a [ManaUnit],
    /// Sources whose remaining untapped state may matter to choices already
    /// made for the spell or ability, such as an Aura's chosen land.
    pub(super) protected_sources: &'a [vizier_core::ObjectId],
    pub(super) static_cost_sources: &'a [vizier_core::ObjectId],
    /// Reserved helpers that need a mana activation before their untap cost.
    pub(super) required_taps: &'a [ObjectId],
}

pub(super) fn find_plan(request: &PlanRequest<'_>) -> Option<Vec<ManaAbilityActivation>> {
    find_plan_with_limit(request, Some(4_096))
}

#[cfg(feature = "performance-harness")]
pub(super) fn find_plan_exhaustive(
    request: &PlanRequest<'_>,
) -> Option<Vec<ManaAbilityActivation>> {
    find_plan_with_limit(request, None)
}

fn find_plan_with_limit(
    request: &PlanRequest<'_>,
    visit_limit: Option<usize>,
) -> Option<Vec<ManaAbilityActivation>> {
    search_plan(request, visit_limit, false).or_else(|| {
        with_dependent_delve(request, |request| search_plan(request, visit_limit, true))
    })
}

fn search_plan(
    request: &PlanRequest<'_>,
    visit_limit: Option<usize>,
    dependent_delve: bool,
) -> Option<Vec<ManaAbilityActivation>> {
    // No additional source is the unique minimum-source, zero-loss plan.
    // Keep binding manual activations. Unused sources cannot improve this
    // completion or make an already payable pool appear unpayable.
    if request.required_taps.is_empty()
        && let Some(record) = floating_payment(request)
    {
        return Some(completed_sources(request.selected.to_vec(), &record));
    }
    let (available, sources) = payment_options(request, dependent_delve)?;
    let mut counted = super::payment::sources::CountedPlanProbe::for_offers(
        request.engine,
        request.player,
        request.subject,
        request.available,
    );
    let source_count = sources.len();
    let life_budget = source_life_budget(request, &available).ok()?;
    if let Some(limit) = visit_limit
        .filter(|_| counted.is_none() && life_budget.is_none() && request.required_taps.is_empty())
    {
        match equivalent_free_source_plan(request, &available, &sources, limit) {
            EquivalentSourcePlan::NotApplicable => {}
            EquivalentSourcePlan::Result(plan) => return plan,
        }
        match groups::fixed_source_plan(request, &available, &sources, limit) {
            EquivalentSourcePlan::NotApplicable => {}
            EquivalentSourcePlan::Result(plan) => return plan,
        }
    }
    let capacity = visit_limit.and_then(|_| capacity::Capacity::new(request, &available));
    let mut best = damage::BestPlans::default();
    for activation_count in request.required_taps.len()..=source_count {
        let Some((options, sources)) =
            capacity::options_for_count(capacity.as_ref(), activation_count, &available, &sources)
        else {
            continue;
        };
        let mut search = PaymentPlanSearch {
            life_loss_ceiling: best.ceiling(),
            order_sensitive: counted.is_some()
                || options.iter().any(|option| !option.requirements.is_empty()),
            counted: counted.as_mut(),
            available: options,
            sources,
            life_budget,
            requirements: request.requirements,
            spend_kind: request.spend_kind.clone(),
            unlimited_mana: request.unlimited_mana,
            permissions: request.permissions,
            activation_permissions: request.activation_permissions,
            selected: request.selected,
            required_taps: request.required_taps,
            visit_limit,
            visited: 0,
            candidates: Vec::new(),
            stop_after_first: false,
        };
        if !search.collect(activation_count, request.base_pool) {
            return None;
        }
        best.consider(&available, search.candidates);
        if best.is_safe() {
            break;
        }
    }
    best.finish(request)
}

/// Whether any plan pays the request. The search stops at the first plan it
/// finds and ranks nothing, which is all a question of payability needs.
pub(super) fn plan_exists(request: &PlanRequest<'_>) -> bool {
    has_plan(request, false)
        || with_dependent_delve(request, |request| has_plan(request, true).then_some(())).is_some()
}

fn has_plan(request: &PlanRequest<'_>, dependent_delve: bool) -> bool {
    if request.required_taps.is_empty() && floating_payment(request).is_some() {
        return true;
    }
    let visit_limit = 4_096;
    let Some((available, sources)) = payment_options(request, dependent_delve) else {
        return false;
    };
    let mut counted = super::payment::sources::CountedPlanProbe::for_offers(
        request.engine,
        request.player,
        request.subject,
        request.available,
    );
    let source_count = sources.len();
    let Ok(life_budget) = source_life_budget(request, &available) else {
        return false;
    };
    if counted.is_none() && life_budget.is_none() && request.required_taps.is_empty() {
        match equivalent_free_source_plan(request, &available, &sources, visit_limit) {
            EquivalentSourcePlan::NotApplicable => {}
            EquivalentSourcePlan::Result(plan) => return plan.is_some(),
        }
        if let Some(exists) =
            groups::fixed_source_plan_exists(request, &available, &sources, visit_limit)
        {
            return exists;
        }
    }
    let capacity = capacity::Capacity::new(request, &available);
    for activation_count in request.required_taps.len()..=source_count {
        let Some((options, sources)) =
            capacity::options_for_count(capacity.as_ref(), activation_count, &available, &sources)
        else {
            continue;
        };
        let mut search = PaymentPlanSearch {
            life_loss_ceiling: damage::BestPlans::default().ceiling(),
            order_sensitive: counted.is_some()
                || options.iter().any(|option| !option.requirements.is_empty()),
            counted: counted.as_mut(),
            available: options,
            sources,
            life_budget,
            requirements: request.requirements,
            spend_kind: request.spend_kind.clone(),
            unlimited_mana: request.unlimited_mana,
            permissions: request.permissions,
            activation_permissions: request.activation_permissions,
            selected: request.selected,
            required_taps: request.required_taps,
            visit_limit: Some(visit_limit),
            visited: 0,
            candidates: Vec::new(),
            stop_after_first: true,
        };
        if !search.collect(activation_count, request.base_pool) {
            return false;
        }
        if !search.candidates.is_empty() {
            return true;
        }
    }
    false
}

// A life cost must be affordable even when the generated mana would pay
// the spell. Damage remains a ranking penalty and can be lethal.
fn source_life_budget(
    request: &PlanRequest<'_>,
    options: &[PaymentOption],
) -> Result<Option<u64>, ()> {
    if options.iter().all(|option| option.life_cost == 0) {
        return Ok(None);
    }
    let remaining = request
        .engine
        .life_after_mana_sources(request.player, request.selected)
        .ok_or(())?;
    Ok(Some(u64::try_from(remaining).unwrap_or_default()))
}

fn floating_payment(request: &PlanRequest<'_>) -> Option<crate::state::PaymentRecord> {
    super::mana::spend_mana(
        request.base_pool,
        request.requirements,
        &request.spend_kind,
        request.permissions,
        request.unlimited_mana,
    )
    .map(|payment| payment.record)
}

fn with_dependent_delve<R>(
    request: &PlanRequest<'_>,
    search: impl FnOnce(&PlanRequest<'_>) -> Option<R>,
) -> Option<R> {
    let engine = request.engine;
    let player = request.player;
    if !super::payment::delve::applies(engine, request.subject) {
        return None;
    }
    let credits = request
        .selected
        .iter()
        .copied()
        .filter_map(|activation| {
            super::payment::delve::from_mana_sacrifice(engine, player, activation)
        })
        .filter(|activation| !request.selected.contains(activation))
        .map(super::payment::delve::unit)
        .collect::<Vec<_>>();
    if credits.is_empty()
        && !request.available.iter().copied().any(|activation| {
            super::payment::delve::from_mana_sacrifice(engine, player, activation).is_some()
        })
    {
        return None;
    }
    let mut pool = request.base_pool.to_vec();
    pool.extend(credits);
    search(&PlanRequest {
        base_pool: &pool,
        ..request.clone()
    })
}

fn completed_sources(
    mut plan: Vec<ManaAbilityActivation>,
    record: &crate::state::PaymentRecord,
) -> Vec<ManaAbilityActivation> {
    for card in super::payment::delve::paid_cards(record) {
        if !plan.contains(&card) {
            plan.push(card);
        }
    }
    plan
}

/// The activations a plan may use, with what each costs and produces, and
/// their distinct sources; none when a source's output or cost is unknown or
/// there are too many sources to enumerate.
fn payment_options(
    request: &PlanRequest<'_>,
    dependent_delve: bool,
) -> Option<(Vec<PaymentOption>, Vec<ObjectId>)> {
    const MAX_ENUMERATED_SOURCES: usize = 32;

    let mut damage = damage::Costs::new(request.engine);
    let mut demand = None;
    let mut available = request
        .available
        .iter()
        .copied()
        .filter_map(|mut activation| {
            if request.required_taps.contains(&activation.source)
                && !super::web_slinging::taps_for_return(request.engine, activation)
            {
                return None;
            }
            let requirements = request
                .engine
                .mana_activation_requirements_with_static_cost_sources(
                    activation,
                    request.static_cost_sources,
                )?;
            if let Some(limit) = request.engine.mana_counter_payment_limit(activation) {
                let demand = *demand.get_or_insert_with(|| maximum_counter_mana_demand(request));
                let base = request.engine.mana_counter_payment_base(activation);
                activation.counters_removed = Some(limit.min(demand.saturating_sub(base)));
            }
            let mut produced = request.engine.mana_units(activation)?;
            if dependent_delve
                && let Some(card) = super::payment::delve::from_mana_sacrifice(
                    request.engine,
                    request.player,
                    activation,
                )
            {
                produced.push(super::payment::delve::unit(card));
            }
            Some(PaymentOption {
                activation,
                life_loss: 0,
                life_cost: request.engine.mana_source_life_cost(activation),
                spend_kind: request
                    .engine
                    .mana_spend_kind_for_activation_source(activation.source),
                requirements,
                produced,
            })
        })
        .collect::<Vec<_>>();
    let sources = available
        .iter()
        .map(|option| option.activation.source)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_payment_search(sources.len(), available.len());
    if sources.len() > MAX_ENUMERATED_SOURCES
        || request
            .required_taps
            .iter()
            .any(|source| sources.binary_search(source).is_err())
    {
        return None;
    }
    for option in &mut available {
        option.life_loss = damage
            .activation_loss(request.engine, request.player, option.activation)?
            .saturating_add(u64::from(option.life_cost));
    }
    Some((available, sources))
}

// A counter source makes one extra mana per counter. Quoting beyond
// everything this payment could spend cannot make a new plan possible.
fn maximum_counter_mana_demand(request: &PlanRequest<'_>) -> u32 {
    let amount = |requirement| {
        u32::try_from(super::payment_requirement::requirement_amount(requirement).get())
            .unwrap_or(u32::MAX)
    };
    let direct = request.requirements.iter().copied().map(amount);
    let activations = request.available.iter().copied().filter_map(|activation| {
        request
            .engine
            .mana_activation_requirements_with_static_cost_sources(
                activation,
                request.static_cost_sources,
            )
    });
    direct
        .chain(activations.flatten().map(amount))
        .fold(0, u32::saturating_add)
}

#[derive(Clone)]
struct PaymentOption {
    life_loss: u64,
    life_cost: u32,
    activation: ManaAbilityActivation,
    spend_kind: super::mana::ManaSpendKind,
    requirements: Vec<ManaRequirement>,
    produced: Vec<ManaUnit>,
}

fn preferred_plan(
    request: &PlanRequest<'_>,
    candidates: Vec<(Vec<ManaAbilityActivation>, crate::state::PaymentRecord)>,
) -> Option<Vec<ManaAbilityActivation>> {
    let expected_riders = candidates
        .first()
        .map(|(_, record)| payment_riders(record))?;
    if candidates
        .iter()
        .any(|(_, record)| payment_riders(record) != expected_riders)
    {
        return None;
    }
    let scores = opportunities::scores(request, &candidates);
    candidates
        .into_iter()
        .enumerate()
        .min_by_key(|(index, (plan, _))| {
            let (irreversible, protected, creatures, colored, nonlands, flexibility, sources) =
                plan_preference(request, plan);
            (
                irreversible,
                protected,
                std::cmp::Reverse(scores.as_ref().map_or(0, |scores| scores[*index])),
                creatures,
                colored,
                nonlands,
                flexibility,
                sources,
            )
        })
        .map(|(_, (plan, _))| plan)
}

/// Ranks equally legal, minimum-source plans by the resources they leave open.
/// Lower is preferred: irreversible sources last, then creatures, then
/// flexible and non-land sources. For generic-only costs, naturally colorless
/// production is preferred so colored sources remain available for later
/// spells and abilities.
fn plan_preference(
    request: &PlanRequest<'_>,
    plan: &[ManaAbilityActivation],
) -> (u32, u32, u32, u32, u32, u32, Vec<vizier_core::ObjectId>) {
    let generic_only = request
        .requirements
        .iter()
        .all(|requirement| matches!(requirement, crate::state::ManaRequirement::Generic(_)));
    let mut irreversible = 0;
    let mut protected = 0;
    let mut creatures = 0;
    let mut colored_for_generic = 0;
    let mut nonlands = 0;
    let mut flexibility = 0;
    let mut sources = Vec::new();
    for activation in plan {
        if sources.contains(&activation.source) {
            continue;
        }
        sources.push(activation.source);
        let preference = source_preference(request, *activation, generic_only);
        irreversible += preference.0;
        protected += preference.1;
        creatures += preference.2;
        colored_for_generic += preference.3;
        nonlands += preference.4;
        flexibility += preference.5;
    }
    sources.sort_unstable();
    (
        irreversible,
        protected,
        creatures,
        colored_for_generic,
        nonlands,
        flexibility,
        sources,
    )
}

type SourcePreference = (u32, u32, u32, u32, u32, u32, vizier_core::ObjectId);

fn source_preference(
    request: &PlanRequest<'_>,
    activation: ManaAbilityActivation,
    generic_only: bool,
) -> SourcePreference {
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_payment_preference_characteristic_lookups(2);
    let ability = request
        .engine
        .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
        .and_then(|ability| ability.activation.as_ref());
    let irreversible = u32::from(
        super::payment::delve::is_delve(activation)
            || ability.is_some_and(|ability| ability.source_disposition.leaves_battlefield()),
    );
    let protected = u32::from(request.protected_sources.contains(&activation.source));
    let creatures = u32::from(request.engine.is_current_creature(activation.source));
    let land = request
        .engine
        .object_has_permanent_type(activation.source, vizier_content_magic::PermanentType::Land)
        .unwrap_or(false);
    let naturally_colorless = request.engine.mana_units(activation).is_some_and(|units| {
        !units.is_empty()
            && units
                .iter()
                .all(|unit| unit.kind == crate::state::ManaKind::Colorless)
    });
    let colored_for_generic = u32::from(generic_only && !naturally_colorless);
    let nonlands = u32::from(!land && !naturally_colorless);
    let flexibility = u32::try_from(
        request
            .available
            .iter()
            .filter(|candidate| candidate.source == activation.source)
            .count(),
    )
    .unwrap_or(u32::MAX);
    (
        irreversible,
        protected,
        creatures,
        colored_for_generic,
        nonlands,
        flexibility,
        activation.source,
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProducedUnitSignature {
    kind: ManaKind,
    amount: i64,
    restrictions: Vec<ManaRestrictionId>,
    cast_only: Option<crate::state::ManaCastRestriction>,
    riders: Vec<ManaRiderId>,
    snow: bool,
    expires: ManaExpiry,
}

#[derive(PartialEq, Eq)]
struct ActivationOptionSignature {
    life_loss: u64,
    ability_ordinal: u32,
    mana_kind: Option<ManaKind>,
    source_symbol_tap_state: Option<bool>,
    source_disposition: vizier_content_magic::ActivationSourceDisposition,
    produced: Vec<ProducedUnitSignature>,
    requirements: Vec<ManaRequirement>,
}

#[derive(PartialEq, Eq)]
struct SourceCapabilitySignature {
    creature: bool,
    land: bool,
    options: Vec<ActivationOptionSignature>,
    untap_replaced_by_stun: bool,
    // Keep sources with other abilities distinct. Even identical abilities
    // can have different effective costs, counters, or per-source use limits.
    other_ability_source: Option<vizier_core::ObjectId>,
}

#[derive(Clone)]
struct EquivalentSource {
    source: vizier_core::ObjectId,
    options: Vec<PaymentOption>,
    preference: SourcePreference,
}

fn equivalent_free_source_plan(
    request: &PlanRequest<'_>,
    available: &[PaymentOption],
    sources: &[vizier_core::ObjectId],
    visit_limit: usize,
) -> EquivalentSourcePlan {
    if available.is_empty()
        || available
            .iter()
            .any(|option| !option.requirements.is_empty())
    {
        return EquivalentSourcePlan::NotApplicable;
    }
    let generic_only = request
        .requirements
        .iter()
        .all(|requirement| matches!(requirement, ManaRequirement::Generic(_)));
    let mut equivalent = Vec::with_capacity(sources.len());
    let mut expected_signature = None;
    for source in sources {
        let mut options = available
            .iter()
            .filter(|option| option.activation.source == *source)
            .cloned()
            .collect::<Vec<_>>();
        options.sort_unstable_by_key(|option| {
            (
                option.activation.ability_ordinal,
                option.activation.mana_kind,
            )
        });
        let Some(signature) = source_capability_signature(request, *source, &options) else {
            return EquivalentSourcePlan::NotApplicable;
        };
        if expected_signature
            .as_ref()
            .is_some_and(|expected| expected != &signature)
        {
            return EquivalentSourcePlan::NotApplicable;
        }
        let preference = equivalent_source_preference(request, *source, &signature, generic_only);
        expected_signature = Some(signature);
        equivalent.push(EquivalentSource {
            source: *source,
            preference,
            options,
        });
    }
    equivalent.sort_unstable_by_key(|source| source.preference);
    #[cfg(any(test, feature = "runtime-profiling"))]
    let mut branches_pruned = 0;
    let mut best = damage::BestPlans::default();
    for activation_count in 0..=sources.len() {
        let mut chosen = equivalent[..activation_count].to_vec();
        chosen.sort_unstable_by_key(|source| source.source);
        let rows = chosen
            .into_iter()
            .map(|source| source.options)
            .collect::<Vec<_>>();
        let mut search = optimized::Rules::new(request);
        let completed = vizier_engine::producer_optimization::equivalent(
            &mut search,
            &rows,
            request.base_pool,
            vizier_engine::producer_optimization::Limits {
                penalty_ceiling: best.ceiling(),
                visit_limit: Some(visit_limit),
            },
            &mut vizier_engine::producer_optimization::Progress::default(),
        );
        #[cfg(any(test, feature = "runtime-profiling"))]
        {
            branches_pruned += binomial(sources.len(), activation_count).saturating_sub(1);
        }
        if !completed {
            #[cfg(any(test, feature = "runtime-profiling"))]
            record_equivalent_source_counts(sources.len(), branches_pruned);
            return EquivalentSourcePlan::Result(None);
        }
        best.consider(available, search.candidates);
        if best.is_safe() {
            let plan = best.finish(request);
            #[cfg(any(test, feature = "runtime-profiling"))]
            record_equivalent_source_counts(sources.len(), branches_pruned);
            return EquivalentSourcePlan::Result(plan);
        }
    }
    #[cfg(any(test, feature = "runtime-profiling"))]
    record_equivalent_source_counts(sources.len(), branches_pruned);
    EquivalentSourcePlan::Result(best.finish(request))
}

enum EquivalentSourcePlan {
    NotApplicable,
    Result(Option<Vec<ManaAbilityActivation>>),
}

fn source_capability_signature(
    request: &PlanRequest<'_>,
    source: vizier_core::ObjectId,
    options: &[PaymentOption],
) -> Option<SourceCapabilitySignature> {
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_payment_preference_characteristic_lookups(2);
    let current = request.engine.current_characteristics(source).ok()?;
    let option_signatures = options
        .iter()
        .map(|option| {
            let (source_symbol_tap_state, source_disposition) =
                if super::payment::convoke::is_tapping(option.activation) {
                    (
                        Some(true),
                        vizier_content_magic::ActivationSourceDisposition::None,
                    )
                } else if super::payment::delve::is_delve(option.activation) {
                    (
                        None,
                        vizier_content_magic::ActivationSourceDisposition::Exile,
                    )
                } else {
                    let activation = request
                        .engine
                        .effective_mana_ability_definition(
                            source,
                            option.activation.ability_ordinal,
                        )?
                        .activation
                        .as_ref()?;
                    (
                        activation.source_symbol_tap_state(),
                        activation.source_disposition,
                    )
                };
            Some(ActivationOptionSignature {
                life_loss: option.life_loss,
                ability_ordinal: option.activation.ability_ordinal,
                mana_kind: option.activation.mana_kind,
                source_symbol_tap_state,
                source_disposition,
                produced: produced_signature(option),
                requirements: option.requirements.clone(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(SourceCapabilitySignature {
        other_ability_source: request
            .engine
            .effective_activated_abilities(source)?
            .first()
            .map(|_| source),
        creature: request
            .engine
            .pack
            .creature_type()
            .is_some_and(|creature| current.type_line.card_types.contains(&creature)),
        land: request
            .engine
            .pack
            .land_type()
            .is_some_and(|land| current.type_line.card_types.contains(&land)),
        untap_replaced_by_stun: option_signatures
            .iter()
            .any(|option| option.source_symbol_tap_state == Some(false))
            && super::stun::count(request.engine.rules_query(), source).get() > 0,
        options: option_signatures,
    })
}

fn equivalent_source_preference(
    request: &PlanRequest<'_>,
    source: vizier_core::ObjectId,
    capability: &SourceCapabilitySignature,
    generic_only: bool,
) -> SourcePreference {
    let option = &capability.options[0];
    let irreversible = u32::from(option.source_disposition.leaves_battlefield());
    let protected = u32::from(request.protected_sources.contains(&source));
    let creatures = u32::from(capability.creature);
    let naturally_colorless = !option.produced.is_empty()
        && option
            .produced
            .iter()
            .all(|unit| unit.kind == ManaKind::Colorless);
    let colored_for_generic = u32::from(generic_only && !naturally_colorless);
    let nonlands = u32::from(!capability.land && !naturally_colorless);
    let flexibility = u32::try_from(capability.options.len()).unwrap_or(u32::MAX);
    (
        irreversible,
        protected,
        creatures,
        colored_for_generic,
        nonlands,
        flexibility,
        source,
    )
}

#[cfg(any(test, feature = "runtime-profiling"))]
fn record_equivalent_source_counts(sources: usize, branches_pruned: usize) {
    crate::state::profile::record_payment_equivalent_sources(
        sources.saturating_sub(1),
        branches_pruned,
    );
}

fn produced_signature(option: &PaymentOption) -> Vec<ProducedUnitSignature> {
    // Source identity and event sequence are payment-record provenance, not
    // spend eligibility. The chosen real activations restore both values when
    // the plan is committed; every spend-relevant field remains in this key.
    pool_signature(&option.produced)
}

fn pool_signature(pool: &[ManaUnit]) -> Vec<ProducedUnitSignature> {
    pool.iter()
        .map(|unit| ProducedUnitSignature {
            kind: unit.kind,
            amount: unit.amount.get(),
            restrictions: unit.restrictions.clone(),
            cast_only: unit.cast_only.clone(),
            riders: unit.riders.clone(),
            snow: unit.snow,
            expires: unit.expires,
        })
        .collect()
}

#[cfg(any(test, feature = "runtime-profiling"))]
fn binomial(total: usize, selected: usize) -> usize {
    let selected = selected.min(total.saturating_sub(selected));
    (0..selected).fold(1_usize, |value, index| {
        value
            .saturating_mul(total - index)
            .checked_div(index + 1)
            .unwrap_or(usize::MAX)
    })
}

struct PaymentPlanSearch<'a, 'b> {
    available: Vec<PaymentOption>,
    sources: Vec<vizier_core::ObjectId>,
    order_sensitive: bool,
    counted: Option<&'b mut super::payment::sources::CountedPlanProbe<'a>>,
    life_loss_ceiling: u64,
    life_budget: Option<u64>,
    requirements: &'a [ManaRequirement],
    spend_kind: super::mana::ManaSpendKind,
    unlimited_mana: super::mana::UnlimitedMana,
    permissions: &'a super::mana::ManaSpendPermissions,
    activation_permissions: &'a super::mana::ManaSpendPermissions,
    selected: &'a [ManaAbilityActivation],
    required_taps: &'a [ObjectId],
    visit_limit: Option<usize>,
    visited: usize,
    candidates: Vec<(Vec<ManaAbilityActivation>, crate::state::PaymentRecord)>,
    stop_after_first: bool,
}

#[path = "payment_search_traversal.rs"]
mod traversal;

#[cfg(test)]
pub(super) fn unique_rider_plan(
    candidates: Vec<(Vec<ManaAbilityActivation>, crate::state::PaymentRecord)>,
) -> Option<Vec<ManaAbilityActivation>> {
    let mut candidates = candidates.into_iter();
    let (plan, record) = candidates.next()?;
    let expected = payment_riders(&record);
    candidates
        .all(|(_, candidate)| payment_riders(&candidate) == expected)
        .then_some(plan)
}

fn payment_riders(record: &crate::state::PaymentRecord) -> BTreeSet<crate::state::ManaRiderId> {
    record
        .payments
        .iter()
        .flat_map(|payment| payment.riders.iter().copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use vizier_content_magic::CardTypeId;
    use vizier_core::{EventSeq, ObjectId};

    use super::{ManaAbilityActivation, PaymentOption, produced_signature};
    use crate::state::{ManaExpiry, ManaKind, ManaRestrictionId, ManaUnit, ObjectReference};

    fn option(restrictions: Vec<ManaRestrictionId>) -> PaymentOption {
        let source = ObjectId::from_parts(0, 1);
        PaymentOption {
            life_loss: 0,
            life_cost: 0,
            activation: ManaAbilityActivation {
                source,
                ability_ordinal: 1,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
            spend_kind: crate::game::mana::ManaSpendKind::ActivatedAbility(Vec::new()),
            requirements: Vec::new(),
            produced: vec![ManaUnit {
                kind: ManaKind::Colorless,
                amount: 1_i64.into(),
                source: ObjectReference::Live(source),
                produced_by: EventSeq(1),
                restrictions,
                riders: Vec::new(),
                snow: false,
                cast_only: None,
                expires: ManaExpiry::Step,
            }],
        }
    }

    #[test]
    fn source_equivalence_keeps_mana_spend_restrictions() {
        let restriction = ManaRestrictionId::cast_spell_with_card_type(CardTypeId::from_index(1))
            .expect("encodable card type");
        assert_ne!(
            produced_signature(&option(Vec::new())),
            produced_signature(&option(vec![restriction]))
        );
    }
}
