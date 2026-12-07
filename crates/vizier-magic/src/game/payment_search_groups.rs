//! Search multiplicities of equivalent fixed-output sources, not their subsets.

use vizier_engine::producer_optimization::{
    GroupConfig, Limits, Progress, fixed_groups as collect_groups,
};

use super::{
    EquivalentSource, EquivalentSourcePlan, ManaRequirement, PaymentOption, PlanRequest,
    SourceCapabilitySignature, damage::BestPlans, equivalent_source_preference,
    source_capability_signature,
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
    for activation_count in 0..=sources.len() {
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
        if !complete {
            return Some(false);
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
    for activation_count in 0..=sources.len() {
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
            return EquivalentSourcePlan::Result(complete.then(|| best.finish(request)).flatten());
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
    let generic_only = request
        .requirements
        .iter()
        .all(|requirement| matches!(requirement, ManaRequirement::Generic(_)));
    let mut groups: Vec<SourceGroup> = Vec::new();
    for source in sources {
        let options = available
            .iter()
            .filter(|option| option.activation.source == *source)
            .cloned()
            .collect::<Vec<_>>();
        // Multiple choices and activation costs retain their existing search.
        if options.len() != 1 {
            return None;
        }
        let signature = source_capability_signature(request, *source, &options)?;
        let preference = equivalent_source_preference(request, *source, &signature, generic_only);
        let member = EquivalentSource {
            source: *source,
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
