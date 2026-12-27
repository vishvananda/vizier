//! A legal payment by direct assignment of sources to cost symbols.
//!
//! The ranked search stops at its visit limit, and it enumerates at most a
//! fixed number of sources. Neither bound says that a cost cannot be paid. This
//! pass then finds a payment without trying sequences. Floating mana and then
//! each source, most preferred first, take a cost symbol when an augmenting
//! path gives them one. For free sources of one mana this is exact, and it
//! spends the least life and then the most preferred sources. A source of more
//! mana takes the option that fills the most symbols. An activation with a mana
//! cost is used when free sources can pay it and it fills more symbols.
//!
//! Work: one assignment visits at most `nodes * symbols` edges for each node,
//! with one node for each mana of a source. Paid activations repeat it at most
//! once for each pair of paid options. The bound is polynomial in the sources,
//! their options and the cost.

use std::collections::BTreeSet;

use vizier_core::ObjectId;

use super::{
    ManaAbilityActivation, ManaRequirement, ManaUnit, PaymentOption, PlanRequest, source_preference,
};
use crate::game::{mana, payment_requirement::requirement_amount};

/// The most cost symbols that one assignment covers.
const MAX_SYMBOLS: usize = 1_024;

pub(super) fn plan(
    request: &PlanRequest<'_>,
    available: &[PaymentOption],
) -> Option<Vec<ManaAbilityActivation>> {
    let sources = supply(request, available);
    let symbols = symbols(request.requirements)?;
    let mut spent = BTreeSet::new();
    let mut floating = request.base_pool.to_vec();
    let mut order: Vec<&PaymentOption> = Vec::new();
    let mut main = assign(
        request,
        &symbols,
        &request.spend_kind,
        request.permissions,
        &floating,
        &sources,
        &spent,
    );
    while main.unfilled > 0 {
        let step = sources.iter().find_map(|source| {
            if spent.contains(&source.object) {
                return None;
            }
            source.paid.iter().find_map(|option| {
                let mut used = spent.clone();
                used.insert(source.object);
                let cost = self::symbols(&option.requirements)?;
                let funding = assign(
                    request,
                    &cost,
                    &option.spend_kind,
                    request.activation_permissions,
                    &[],
                    &sources,
                    &used,
                );
                if funding.unfilled > 0 {
                    return None;
                }
                used.extend(funding.chosen.iter().map(|chosen| chosen.activation.source));
                let mut pool = floating.clone();
                pool.extend_from_slice(&option.produced);
                let next = assign(
                    request,
                    &symbols,
                    &request.spend_kind,
                    request.permissions,
                    &pool,
                    &sources,
                    &used,
                );
                (next.unfilled < main.unfilled).then_some((funding.chosen, *option, used, next))
            })
        })?;
        let (funding, option, used, next) = step;
        order.extend(funding);
        order.push(option);
        floating.extend_from_slice(&option.produced);
        spent = used;
        main = next;
    }
    let funded = order.len();
    order.extend(main.chosen);
    for source in &sources {
        if request.required_taps.contains(&source.object)
            && !order
                .iter()
                .any(|option| option.activation.source == source.object)
        {
            order.push(source.free.first()?);
        }
    }
    // Drop, least preferred first, what the payment does not need.
    let mut record = pay(request, &order)?;
    for index in (funded..order.len()).rev() {
        if request
            .required_taps
            .contains(&order[index].activation.source)
        {
            continue;
        }
        let mut fewer = order.clone();
        fewer.remove(index);
        if let Some(payment) = pay(request, &fewer) {
            order = fewer;
            record = payment;
        }
    }
    if let Some(budget) = super::source_life_budget(request, available).ok()?
        && order
            .iter()
            .map(|option| u64::from(option.life_cost))
            .sum::<u64>()
            > budget
    {
        return None;
    }
    let mut plan = request.selected.to_vec();
    plan.extend(order.iter().flat_map(|option| option.activations()));
    let plan = super::completed_sources(plan, &record);
    let mut counted = crate::game::payment::sources::CountedPlanProbe::for_offers(
        request.engine,
        request.player,
        request.subject,
        request.available,
    );
    if counted
        .as_mut()
        .is_some_and(|counted| !counted.admits(&plan))
    {
        return None;
    }
    Some(plan)
}

/// One option of a source, with the symbols that it can pay.
type SymbolChoice<'a> = (&'a PaymentOption, Vec<usize>);

struct Source<'a> {
    object: ObjectId,
    free: Vec<&'a PaymentOption>,
    paid: Vec<&'a PaymentOption>,
}

/// The sources that are not chosen yet, most preferred first: a required tap,
/// then the least life, then the order of the ranked search.
fn supply<'a>(request: &PlanRequest<'_>, available: &'a [PaymentOption]) -> Vec<Source<'a>> {
    let mut sources = Vec::<Source<'a>>::new();
    for option in available {
        let id = option.activation.source;
        if request.selected.iter().any(|item| item.source == id) {
            continue;
        }
        let index = sources
            .iter()
            .position(|source| source.object == id)
            .unwrap_or_else(|| {
                sources.push(Source {
                    object: id,
                    free: Vec::new(),
                    paid: Vec::new(),
                });
                sources.len() - 1
            });
        if option.requirements.is_empty() {
            sources[index].free.push(option);
        } else {
            sources[index].paid.push(option);
        }
    }
    sources.sort_by_cached_key(|source| {
        let options = || source.free.iter().chain(&source.paid);
        (
            !request.required_taps.contains(&source.object),
            options().map(|option| option.life_cost).min(),
            options().map(|option| option.life_loss).min(),
            options()
                .map(|option| source_preference(request, option.activation))
                .min(),
        )
    });
    sources
}

/// One requirement of one mana for each mana of a cost.
fn symbols(requirements: &[ManaRequirement]) -> Option<Vec<ManaRequirement>> {
    let mut symbols = Vec::new();
    for requirement in requirements {
        let amount = usize::try_from(requirement_amount(*requirement).get()).ok()?;
        if amount > MAX_SYMBOLS - symbols.len() {
            return None;
        }
        let one = match *requirement {
            ManaRequirement::Generic(_) => ManaRequirement::Generic(1_i64.into()),
            ManaRequirement::Colored(color, _) => ManaRequirement::Colored(color, 1_i64.into()),
            ManaRequirement::Hybrid(first, second, _) => {
                ManaRequirement::Hybrid(first, second, 1_i64.into())
            }
            ManaRequirement::Colorless(_) => ManaRequirement::Colorless(1_i64.into()),
            ManaRequirement::Snow(_) => ManaRequirement::Snow(1_i64.into()),
        };
        symbols.extend(std::iter::repeat_n(one, amount));
    }
    Some(symbols)
}

#[derive(Clone)]
struct Matching {
    /// The symbols that each node can pay.
    edges: Vec<Vec<usize>>,
    /// The node that pays each symbol.
    owner: Vec<Option<usize>>,
}

impl Matching {
    /// Adds a node and gives it a symbol if an augmenting path does. A node
    /// that has a symbol keeps one.
    fn add(&mut self, edges: Vec<usize>) -> bool {
        self.edges.push(edges);
        let mut seen = vec![false; self.owner.len()];
        self.augment(self.edges.len() - 1, &mut seen)
    }

    fn augment(&mut self, node: usize, seen: &mut [bool]) -> bool {
        for index in 0..self.edges[node].len() {
            let symbol = self.edges[node][index];
            if std::mem::replace(&mut seen[symbol], true) {
                continue;
            }
            let other = self.owner[symbol];
            if other.is_none_or(|other| self.augment(other, seen)) {
                self.owner[symbol] = Some(node);
                return true;
            }
        }
        false
    }

    fn unfilled(&self) -> usize {
        self.owner.iter().filter(|owner| owner.is_none()).count()
    }
}

struct Assignment<'a> {
    chosen: Vec<&'a PaymentOption>,
    unfilled: usize,
}

/// Assigns the floating mana and the free options of the unspent sources to
/// the symbols of one cost.
fn assign<'a>(
    request: &PlanRequest<'_>,
    symbols: &[ManaRequirement],
    spend_kind: &mana::ManaSpendKind,
    permissions: &mana::ManaSpendPermissions,
    floating: &[ManaUnit],
    sources: &[Source<'a>],
    spent: &BTreeSet<ObjectId>,
) -> Assignment<'a> {
    let pays = |pool: &[ManaUnit], symbol: &ManaRequirement| {
        mana::spend_mana(
            pool,
            std::slice::from_ref(symbol),
            spend_kind,
            permissions,
            request.unlimited_mana,
        )
        .is_some()
    };
    // Unlimited mana pays its symbols without a source.
    let symbols = symbols
        .iter()
        .filter(|symbol| !pays(&[], symbol))
        .copied()
        .collect::<Vec<_>>();
    let edges = |units: &[ManaUnit]| -> Vec<Vec<usize>> {
        units
            .iter()
            .flat_map(|unit| {
                let mut one = unit.clone();
                one.amount = 1_i64.into();
                let edges = (0..symbols.len())
                    .filter(|index| pays(std::slice::from_ref(&one), &symbols[*index]))
                    .collect::<Vec<_>>();
                let amount = usize::try_from(unit.amount.get()).unwrap_or_default();
                std::iter::repeat_n(edges, amount.min(symbols.len()))
            })
            .collect()
    };
    let mut matching = Matching {
        edges: Vec::new(),
        owner: vec![None; symbols.len()],
    };
    for node in edges(floating) {
        matching.add(node);
    }
    // Each source of one mana may use any of its options; its node records
    // which symbols each option pays.
    let mut single: Vec<(usize, Vec<SymbolChoice<'a>>)> = Vec::new();
    let mut multiple: Vec<&'a PaymentOption> = Vec::new();
    for source in sources {
        if matching.unfilled() == 0 {
            break;
        }
        if spent.contains(&source.object) || source.free.is_empty() {
            continue;
        }
        let options = source
            .free
            .iter()
            .map(|option| (*option, edges(&option.produced)))
            .collect::<Vec<_>>();
        if options.iter().all(|(_, nodes)| nodes.len() <= 1) {
            let options = options
                .into_iter()
                .map(|(option, nodes)| (option, nodes.into_iter().flatten().collect::<Vec<_>>()))
                .collect::<Vec<_>>();
            let mut union = options
                .iter()
                .flat_map(|(_, symbols)| symbols.iter().copied())
                .collect::<Vec<_>>();
            union.sort_unstable();
            union.dedup();
            let node = matching.edges.len();
            if matching.add(union) {
                single.push((node, options));
            }
            continue;
        }
        let mut best: Option<(Matching, &'a PaymentOption)> = None;
        for (option, nodes) in options {
            let mut trial = matching.clone();
            for node in nodes {
                trial.add(node);
            }
            let unfilled = best
                .as_ref()
                .map_or_else(|| matching.unfilled(), |(best, _)| best.unfilled());
            if trial.unfilled() < unfilled {
                best = Some((trial, option));
            }
        }
        if let Some((trial, option)) = best {
            matching = trial;
            multiple.push(option);
        }
    }
    let mut chosen = single
        .into_iter()
        .filter_map(|(node, options)| {
            let symbol = matching
                .owner
                .iter()
                .position(|owner| *owner == Some(node))?;
            options
                .into_iter()
                .find_map(|(option, symbols)| symbols.contains(&symbol).then_some(option))
        })
        .collect::<Vec<_>>();
    chosen.extend(multiple);
    Assignment {
        chosen,
        unfilled: matching.unfilled(),
    }
}

/// The payment record of these activations in this order, if they pay.
fn pay(request: &PlanRequest<'_>, order: &[&PaymentOption]) -> Option<crate::state::PaymentRecord> {
    let mut pool = request.base_pool.to_vec();
    for option in order {
        pool = mana::spend_mana(
            &pool,
            &option.requirements,
            &option.spend_kind,
            request.activation_permissions,
            request.unlimited_mana,
        )?
        .remaining;
        pool.extend_from_slice(&option.produced);
    }
    mana::spend_mana(
        &pool,
        request.requirements,
        &request.spend_kind,
        request.permissions,
        request.unlimited_mana,
    )
    .map(|payment| payment.record)
}
