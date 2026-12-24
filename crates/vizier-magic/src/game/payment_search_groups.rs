//! Search multiplicities of equivalent fixed-output sources, not their subsets.

use vizier_engine::producer_optimization::{
    GroupConfig, Limits, Progress, fixed_groups as collect_groups,
};

use super::{
    EquivalentSource, EquivalentSourcePlan, PaymentOption, PlanRequest, SourceCapabilitySignature,
    capacity::least_count, damage::BestPlans, options_by_source, source_capability_signature,
    source_preference,
};

#[cfg(any(test, feature = "runtime-profiling"))]
use super::binomial;

struct SourceGroup {
    signature: SourceCapabilitySignature,
    sources: Vec<EquivalentSource>,
}

/// Whether any plan over fixed sources pays the request, without ranking:
/// none when the sources are not all fixed.
pub(super) fn fixed_source_plan_exists(
    request: &PlanRequest<'_>,
    available: &[PaymentOption],
    sources: &[vizier_core::ObjectId],
    visit_limit: usize,
) -> Option<bool> {
    let groups = source_groups(request, available, sources)?;
    let members = group_members(&groups);
    for activation_count in least_count(request, available)..=sources.len() {
        let mut search = super::optimized::Rules::new(request);
        let complete = collect_groups(
            &mut search,
            &members,
            request.base_pool,
            GroupConfig {
                activation_count,
                limits: Limits {
                    penalty_ceiling: BestPlans::default().ceiling(),
                    visit_limit: Some(visit_limit),
                },
            },
            &mut Progress::default(),
        );
        if !search.candidates.is_empty() {
            return Some(true);
        }
        // The plain search decides what a truncated count does not.
        if !complete {
            return None;
        }
    }
    Some(false)
}

pub(super) fn fixed_source_plan(
    request: &PlanRequest<'_>,
    available: &[PaymentOption],
    sources: &[vizier_core::ObjectId],
    visit_limit: usize,
) -> EquivalentSourcePlan {
    let Some(groups) = source_groups(request, available, sources) else {
        return EquivalentSourcePlan::NotApplicable;
    };
    let members = group_members(&groups);
    #[cfg(any(test, feature = "runtime-profiling"))]
    let mut branches_pruned = 0;
    let mut best = BestPlans::default();
    let least = least_count(request, available);
    if least > sources.len() {
        return EquivalentSourcePlan::Result(None);
    }
    for activation_count in least..=sources.len() {
        let mut search = super::optimized::Rules::new(request);
        let mut progress = Progress::default();
        let complete = collect_groups(
            &mut search,
            &members,
            request.base_pool,
            GroupConfig {
                activation_count,
                limits: Limits {
                    penalty_ceiling: best.ceiling(),
                    visit_limit: Some(visit_limit),
                },
            },
            &mut progress,
        );
        #[cfg(any(test, feature = "runtime-profiling"))]
        {
            branches_pruned +=
                binomial(sources.len(), activation_count).saturating_sub(progress.combinations);
        }
        best.consider(available, search.candidates);
        if !complete || best.is_safe() || activation_count == sources.len() {
            #[cfg(any(test, feature = "runtime-profiling"))]
            crate::state::profile::record_payment_equivalent_sources(
                sources.len() - groups.len(),
                branches_pruned,
            );
            let plan = best.finish(request);
            return if complete || plan.is_some() {
                EquivalentSourcePlan::Result(plan)
            } else {
                EquivalentSourcePlan::Truncated
            };
        }
    }
    unreachable!("the final source count returns a result")
}

fn source_groups(
    request: &PlanRequest<'_>,
    available: &[PaymentOption],
    sources: &[vizier_core::ObjectId],
) -> Option<Vec<SourceGroup>> {
    if available.is_empty()
        || available
            .iter()
            .any(|option| !option.requirements.is_empty())
    {
        return None;
    }
    let mut groups: Vec<SourceGroup> = Vec::new();
    let mut by_source = options_by_source(available);
    for source in sources {
        let options = by_source.remove(source).unwrap_or_default();
        // Multiple choices and activation costs retain their existing search.
        if options.len() != 1 {
            return None;
        }
        let signature = source_capability_signature(request, *source, &options)?;
        let preference = source_preference(request, options[0].activation);
        let member = EquivalentSource {
            options,
            preference,
        };
        if let Some(group) = groups.iter_mut().find(|group| group.signature == signature) {
            group.sources.push(member);
        } else {
            groups.push(SourceGroup {
                signature,
                sources: vec![member],
            });
        }
    }
    if groups.len() == sources.len() {
        return None;
    }
    for group in &mut groups {
        group
            .sources
            .sort_unstable_by_key(|source| source.preference);
    }
    Some(groups)
}

fn group_members(groups: &[SourceGroup]) -> Vec<Vec<PaymentOption>> {
    groups
        .iter()
        .map(|group| {
            group
                .sources
                .iter()
                .map(|source| source.options[0].clone())
                .collect()
        })
        .collect()
}
