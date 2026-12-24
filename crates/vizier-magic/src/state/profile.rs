use std::cell::RefCell;
#[cfg(any(test, feature = "runtime-profiling"))]
use vizier_rules::ProposalKind;
#[cfg(feature = "runtime-profiling")]
pub use vizier_search::profile::cpu_now;
#[cfg(feature = "runtime-profiling")]
pub(crate) use vizier_search::profile::record_memo_lookup;
pub use vizier_search::profile::{Span, span};
thread_local! {
    static ACTIVE: RefCell<Option<TransitionCounts>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "performance-harness", derive(serde::Serialize))]
pub(crate) struct TransitionCounts {
    /// Beta cutoffs, those taken on the first action tried, and the actions
    /// tried across all of them.
    pub(crate) cutoffs: usize,
    pub(crate) first_action_cutoffs: usize,
    pub(crate) cutoff_actions_tried: usize,
    pub(crate) canonical_hashes: usize,
    pub(crate) full_validations: usize,
    pub(crate) incremental_hash_initializations: usize,
    pub(crate) incremental_hash_batch_updates: usize,
    pub(crate) incremental_hash_reference_checks: usize,
    pub(crate) memo_renewals: usize,
    pub(crate) memo_layer_insertions: usize,
    pub(crate) memo_inherit_attempts: usize,
    pub(crate) memo_inherit_missing_parent: usize,
    pub(crate) memo_inherit_layers: usize,
    pub(crate) memo_flattenings: usize,
    pub(crate) memo_flatten_ancestors: usize,
    pub(crate) memo_lookup_calls: usize,
    pub(crate) memo_lookup_probes: usize,
    pub(crate) memo_lookup_direct_hits: usize,
    pub(crate) memo_lookup_inherited_hits: usize,
    pub(crate) memo_lookup_board_misses: usize,
    pub(crate) memo_lookup_object_misses: usize,
    pub(crate) memo_lookup_other_misses: usize,
    pub(crate) memo_lookup_miss_probes: usize,
    pub(crate) memo_keep_isolated: usize,
    pub(crate) memo_keep_board: usize,
    pub(crate) staged_queries: usize,
    pub(crate) characteristic_index_builds: usize,
    pub(crate) characteristic_index_invalidations: usize,
    pub(crate) characteristic_index_dirty_effect: usize,
    pub(crate) characteristic_index_dirty_relation: usize,
    pub(crate) characteristic_index_dirty_zone: usize,
    pub(crate) characteristic_index_dirty_manual: usize,
    pub(crate) characteristic_index_dirty_rollback: usize,
    pub(crate) characteristic_effects_scanned: usize,
    pub(crate) characteristic_affected_policy_evaluations: usize,
    pub(crate) characteristic_affected_policy_locked: usize,
    pub(crate) characteristic_affected_policy_per_part: usize,
    pub(crate) characteristic_affected_policy_dynamic: usize,
    pub(crate) characteristic_reference_scans: usize,
    pub(crate) characteristic_reference_effects_scanned: usize,
    pub(crate) target_predicate_visits: usize,
    pub(crate) characteristic_lookups: usize,
    pub(crate) characteristic_candidates: usize,
    /// Matches of the static sources against one object.
    pub(crate) static_contribution_matches: usize,
    pub(crate) characteristic_derivations: usize,
    pub(crate) unmodified_characteristic_derivations: usize,
    pub(crate) characteristic_controller_derivations: usize,
    pub(crate) characteristic_effect_orderings: usize,
    pub(crate) characteristic_effect_parts_ordered: usize,
    pub(crate) characteristic_effect_applications: usize,
    pub(crate) characteristic_count_queries: usize,
    pub(crate) characteristic_count_objects_scanned: usize,
    pub(crate) permanent_condition_queries: usize,
    pub(crate) permanent_condition_cache_hits: usize,
    pub(crate) permanent_condition_cache_misses: usize,
    pub(crate) permanent_condition_reference_checks: usize,
    pub(crate) permanent_condition_candidates: usize,
    pub(crate) permanent_condition_characteristics: usize,
    pub(crate) conditional_duration_queries: usize,
    pub(crate) conditional_duration_index_builds: usize,
    pub(crate) conditional_duration_index_effects_scanned: usize,
    pub(crate) conditional_duration_candidates: usize,
    pub(crate) created_watcher_index_effects_scanned: usize,
    pub(crate) static_source_index_builds: usize,
    pub(crate) static_source_index_invalidations: usize,
    pub(crate) static_source_incremental_refreshes: usize,
    pub(crate) static_source_incremental_objects_visited: usize,
    pub(crate) static_source_objects_scanned: usize,
    pub(crate) static_source_index_candidates: usize,
    pub(crate) static_source_queries: usize,
    pub(crate) keyword_change_source_visits: usize,
    pub(crate) static_source_candidate_visits: usize,
    pub(crate) static_source_reference_scans: usize,
    pub(crate) static_source_reference_objects_scanned: usize,
    pub(crate) static_cost_source_queries: usize,
    pub(crate) static_cost_source_objects_scanned: usize,
    pub(crate) static_cost_source_candidates: usize,
    pub(crate) static_cost_source_grant_fallbacks: usize,
    pub(crate) static_mana_permission_source_queries: usize,
    pub(crate) static_mana_permission_source_objects_scanned: usize,
    pub(crate) static_mana_permission_source_candidates: usize,
    pub(crate) static_mana_permission_source_grant_fallbacks: usize,
    pub(crate) proposal_queries: usize,
    pub(crate) proposal_tap_state_queries: usize,
    pub(crate) proposal_effects_scanned: usize,
    pub(crate) proposal_full_scan_effects: usize,
    pub(crate) proposal_index_builds: usize,
    pub(crate) proposal_index_effects_scanned: usize,
    pub(crate) proposal_index_candidates: usize,
    pub(crate) proposal_candidates: usize,
    pub(crate) proposal_consumed_membership_checks: usize,
    pub(crate) proposal_consumed_ids_copied: usize,
    pub(crate) payment_searches: usize,
    /// Reads of the most mana that a board can produce.
    pub(crate) available_mana_maximums: usize,
    pub(crate) payment_sources: usize,
    pub(crate) payment_options: usize,
    pub(crate) payment_nodes_visited: usize,
    pub(crate) payment_candidates: usize,
    pub(crate) payment_limit_exhaustions: usize,
    pub(crate) payment_equivalent_sources_collapsed: usize,
    pub(crate) payment_branches_pruned: usize,
    pub(crate) payment_max_depth: usize,
    pub(crate) payment_preference_characteristic_lookups: usize,
    pub(crate) programs_verified_at_load: usize,
    pub(crate) resolution_abilities_verified_at_load: usize,
    pub(crate) programs_verified_during_evaluation: usize,
    pub(crate) delayed_trigger_effects_scanned: usize,
    pub(crate) delayed_triggers_materialized: usize,
    pub(crate) combat_membership_candidates: usize,
    pub(crate) combat_membership_removals: usize,
    pub(crate) captured_rule_queries: usize,
    pub(crate) captured_rule_effects_scanned: usize,
    pub(crate) upkeep_history_queries: usize,
    pub(crate) upkeep_history_candidates: usize,
    pub(crate) upkeep_history_reference_objects: usize,
    pub(crate) phase_in_queries: usize,
    pub(crate) phase_in_candidates: usize,
    pub(crate) phase_in_reference_objects: usize,
}

/// The rules-work counters of one profiling session, for benches outside
/// the crate.
#[doc(hidden)]
pub mod bench {
    /// Starts counting.
    pub fn begin() {
        super::begin_transition_counts();
    }

    /// The spans timed since the session began: name, total nanoseconds,
    /// entries. Empty without the profiling feature.
    #[must_use]
    pub fn spans() -> Vec<(&'static str, u64, u64, u64, u64)> {
        vizier_search::profile::spans()
    }

    /// Stops counting and returns all existing rules-work counters.
    ///
    /// # Panics
    /// Panics if no profiling session is active.
    #[cfg(feature = "performance-harness")]
    #[must_use]
    pub fn finish_record() -> serde_json::Value {
        serde_json::to_value(super::finish_transition_counts()).expect("integer counters serialize")
    }

    /// Stops counting and returns the counters that matter to a search node.
    #[must_use]
    pub fn finish() -> Vec<(&'static str, usize)> {
        let counts = super::finish_transition_counts();
        vec![
            ("derivations", counts.characteristic_derivations),
            (
                "controller_derivations",
                counts.characteristic_controller_derivations,
            ),
            ("cutoffs", counts.cutoffs),
            ("first-action cutoffs", counts.first_action_cutoffs),
            ("actions tried to a cutoff", counts.cutoff_actions_tried),
            ("lookups", counts.characteristic_lookups),
            ("effect_orderings", counts.characteristic_effect_orderings),
            ("condition_queries", counts.permanent_condition_queries),
            ("static_cost_queries", counts.static_cost_source_queries),
            ("static_source_queries", counts.static_source_queries),
            ("payment_searches", counts.payment_searches),
            ("canonical_hashes", counts.canonical_hashes),
            ("proposal_queries", counts.proposal_queries),
            ("memo_renewals", counts.memo_renewals),
            ("staged_queries", counts.staged_queries),
            ("effect_index_builds", counts.characteristic_index_builds),
        ]
    }
}

pub(crate) fn begin_transition_counts() {
    ACTIVE.with_borrow_mut(|active| {
        assert!(active.is_none(), "profiling session is already active");
        *active = Some(TransitionCounts::default());
    });
    vizier_search::profile::begin();
}

pub(crate) fn finish_transition_counts() -> TransitionCounts {
    let mut counts =
        ACTIVE.with_borrow_mut(|active| active.take().expect("profiling session is not active"));
    let cutoffs = vizier_search::profile::finish();
    counts.cutoffs = cutoffs.cutoffs;
    counts.first_action_cutoffs = cutoffs.first_action_cutoffs;
    counts.cutoff_actions_tried = cutoffs.cutoff_actions_tried;
    counts
}

#[cfg(any(test, feature = "runtime-profiling"))]
mod recording {
    use super::{ACTIVE, ProposalKind, TransitionCounts};
    use crate::state::CharacteristicIndexDirtyReason;

    pub(super) fn record(update: impl FnOnce(&mut TransitionCounts)) {
        ACTIVE.with_borrow_mut(|active| {
            if let Some(counts) = active.as_mut() {
                update(counts);
            }
        });
    }

    pub(crate) fn record_upkeep_history_query(candidates: usize) {
        record(|counts| {
            counts.upkeep_history_queries += 1;
            counts.upkeep_history_candidates += candidates;
        });
    }

    pub(crate) fn record_upkeep_history_reference_object() {
        record(|counts| counts.upkeep_history_reference_objects += 1);
    }

    pub(crate) fn record_phase_in_query(candidates: usize) {
        record(|counts| {
            counts.phase_in_queries += 1;
            counts.phase_in_candidates += candidates;
        });
    }

    pub(crate) fn record_phase_in_reference_object() {
        record(|counts| counts.phase_in_reference_objects += 1);
    }

    pub(crate) fn record_canonical_hash() {
        record(|counts| counts.canonical_hashes += 1);
    }

    /// A state's memo epoch renewed: everything derived from it forgotten.
    pub(crate) fn record_memo_renewal() {
        record(|counts| counts.memo_renewals += 1);
    }

    /// A query answered on a staged state swapped into the engine.
    pub(crate) fn record_staged_query() {
        record(|counts| counts.staged_queries += 1);
    }

    pub(crate) fn record_permanent_condition_query() {
        record(|counts| counts.permanent_condition_queries += 1);
    }

    pub(crate) fn record_permanent_condition_cache_hit() {
        record(|counts| counts.permanent_condition_cache_hits += 1);
    }

    pub(crate) fn record_permanent_condition_cache_miss() {
        record(|counts| counts.permanent_condition_cache_misses += 1);
    }

    pub(crate) fn record_permanent_condition_reference_check() {
        record(|counts| counts.permanent_condition_reference_checks += 1);
    }

    pub(crate) fn record_permanent_condition_candidate() {
        record(|counts| counts.permanent_condition_candidates += 1);
    }

    pub(crate) fn record_permanent_condition_characteristics() {
        record(|counts| counts.permanent_condition_characteristics += 1);
    }

    pub(crate) fn record_full_validation() {
        record(|counts| counts.full_validations += 1);
    }

    pub(crate) fn record_incremental_hash_initialization() {
        record(|counts| counts.incremental_hash_initializations += 1);
    }

    pub(crate) fn record_incremental_hash_batch_update() {
        record(|counts| counts.incremental_hash_batch_updates += 1);
    }

    pub(crate) fn record_incremental_hash_reference_check() {
        record(|counts| counts.incremental_hash_reference_checks += 1);
    }

    pub(crate) fn record_characteristic_index_build(scanned_effects: usize) {
        record(|counts| {
            counts.characteristic_index_builds += 1;
            counts.characteristic_effects_scanned += scanned_effects;
        });
    }

    pub(crate) fn record_created_watcher_index_build(scanned_effects: usize) {
        record(|counts| counts.created_watcher_index_effects_scanned += scanned_effects);
    }

    pub(crate) fn record_conditional_duration_query() {
        record(|counts| counts.conditional_duration_queries += 1);
    }

    pub(crate) fn record_conditional_duration_index_build(scanned_effects: usize) {
        record(|counts| {
            counts.conditional_duration_index_builds += 1;
            counts.conditional_duration_index_effects_scanned += scanned_effects;
        });
    }

    pub(crate) fn record_conditional_duration_candidates(candidates: usize) {
        record(|counts| counts.conditional_duration_candidates += candidates);
    }

    pub(crate) fn record_characteristic_index_invalidation(reason: CharacteristicIndexDirtyReason) {
        record(|counts| {
            counts.characteristic_index_invalidations += 1;
            match reason {
                CharacteristicIndexDirtyReason::Effect => {
                    counts.characteristic_index_dirty_effect += 1;
                }
                CharacteristicIndexDirtyReason::Relation => {
                    counts.characteristic_index_dirty_relation += 1;
                }
                CharacteristicIndexDirtyReason::Zone => {
                    counts.characteristic_index_dirty_zone += 1;
                }
                #[cfg(any(test, feature = "performance-harness"))]
                CharacteristicIndexDirtyReason::Manual => {
                    counts.characteristic_index_dirty_manual += 1;
                }
                CharacteristicIndexDirtyReason::Rollback => {
                    counts.characteristic_index_dirty_rollback += 1;
                }
            }
        });
    }

    pub(crate) fn record_characteristic_affected_policy_locked() {
        record(|counts| {
            counts.characteristic_affected_policy_evaluations += 1;
            counts.characteristic_affected_policy_locked += 1;
        });
    }

    pub(crate) fn record_characteristic_affected_policy_per_part() {
        record(|counts| {
            counts.characteristic_affected_policy_evaluations += 1;
            counts.characteristic_affected_policy_per_part += 1;
        });
    }

    pub(crate) fn record_characteristic_affected_policy_dynamic() {
        record(|counts| {
            counts.characteristic_affected_policy_evaluations += 1;
            counts.characteristic_affected_policy_dynamic += 1;
        });
    }

    pub(crate) fn record_characteristic_reference_scan(scanned_effects: usize) {
        record(|counts| {
            counts.characteristic_reference_scans += 1;
            counts.characteristic_reference_effects_scanned += scanned_effects;
        });
    }

    pub(crate) fn record_characteristic_candidates(candidates: usize) {
        record(|counts| {
            counts.characteristic_lookups += 1;
            counts.characteristic_candidates += candidates;
        });
    }

    pub(crate) fn record_static_contribution_match() {
        record(|counts| counts.static_contribution_matches += 1);
    }

    pub(crate) fn record_characteristic_derivation() {
        record(|counts| counts.characteristic_derivations += 1);
    }

    pub(crate) fn record_unmodified_characteristic_derivation() {
        record(|counts| counts.unmodified_characteristic_derivations += 1);
    }

    pub(crate) fn record_characteristic_controller_derivation() {
        record(|counts| counts.characteristic_controller_derivations += 1);
    }

    pub(crate) fn record_characteristic_effect_ordering(parts: usize) {
        record(|counts| {
            counts.characteristic_effect_orderings += 1;
            counts.characteristic_effect_parts_ordered += parts;
        });
    }

    pub(crate) fn record_characteristic_effect_application() {
        record(|counts| counts.characteristic_effect_applications += 1);
    }

    pub(crate) fn record_characteristic_count_scan(objects: usize) {
        record(|counts| {
            counts.characteristic_count_queries += 1;
            counts.characteristic_count_objects_scanned += objects;
        });
    }

    pub(crate) fn record_static_contribution_source_index_build(objects: usize, candidates: usize) {
        record(|counts| {
            counts.static_source_index_builds += 1;
            counts.static_source_objects_scanned += objects;
            counts.static_source_index_candidates += candidates;
        });
    }

    pub(crate) fn record_static_contribution_source_refresh(objects: usize) {
        record(|counts| {
            counts.static_source_incremental_refreshes += 1;
            counts.static_source_incremental_objects_visited += objects;
        });
    }

    pub(crate) fn record_static_contribution_source_index_invalidation() {
        record(|counts| counts.static_source_index_invalidations += 1);
    }

    pub(crate) fn record_target_predicate_visit() {
        record(|counts| counts.target_predicate_visits += 1);
    }

    pub(crate) fn record_keyword_change_source_visit() {
        record(|counts| counts.keyword_change_source_visits += 1);
    }

    pub(crate) fn record_static_contribution_source_query(candidates: usize) {
        record(|counts| {
            counts.static_source_queries += 1;
            counts.static_source_candidate_visits += candidates;
        });
    }

    pub(crate) fn record_static_contribution_source_reference_scan(
        objects: usize,
        _candidates: usize,
    ) {
        record(|counts| {
            counts.static_source_reference_scans += 1;
            counts.static_source_reference_objects_scanned += objects;
        });
    }

    pub(crate) fn record_static_cost_source_query(
        objects: usize,
        candidates: usize,
        grant_fallback: bool,
    ) {
        record(|counts| {
            counts.static_cost_source_queries += 1;
            counts.static_cost_source_objects_scanned += objects;
            counts.static_cost_source_candidates += candidates;
            counts.static_cost_source_grant_fallbacks += usize::from(grant_fallback);
        });
    }

    pub(crate) fn record_static_mana_permission_source_query(
        objects: usize,
        candidates: usize,
        grant_fallback: bool,
    ) {
        record(|counts| {
            counts.static_mana_permission_source_queries += 1;
            counts.static_mana_permission_source_objects_scanned += objects;
            counts.static_mana_permission_source_candidates += candidates;
            counts.static_mana_permission_source_grant_fallbacks += usize::from(grant_fallback);
        });
    }

    pub(crate) fn record_proposal_query(
        proposal: ProposalKind,
        full_scan_effects: usize,
        index_candidates: usize,
        applicable_interceptions: usize,
        consumed_membership_checks: usize,
    ) {
        record(|counts| {
            counts.proposal_queries += 1;
            counts.proposal_tap_state_queries += usize::from(proposal == ProposalKind::TapState);
            counts.proposal_effects_scanned += full_scan_effects;
            counts.proposal_full_scan_effects += full_scan_effects;
            counts.proposal_index_candidates += index_candidates;
            counts.proposal_candidates += applicable_interceptions;
            counts.proposal_consumed_membership_checks += consumed_membership_checks;
        });
    }

    pub(crate) fn record_proposal_reference_scan(effects: usize) {
        record(|counts| {
            counts.proposal_effects_scanned += effects;
            counts.proposal_full_scan_effects += effects;
        });
    }

    pub(crate) fn record_proposal_index_build(effects: usize) {
        record(|counts| {
            counts.proposal_index_builds += 1;
            counts.proposal_index_effects_scanned += effects;
            counts.proposal_effects_scanned += effects;
        });
    }

    pub(crate) fn record_proposal_consumed_clone(ids: usize) {
        record(|counts| counts.proposal_consumed_ids_copied += ids);
    }

    pub(crate) fn record_payment_search(sources: usize, options: usize) {
        record(|counts| {
            counts.payment_searches += 1;
            counts.payment_sources += sources;
            counts.payment_options += options;
        });
    }

    pub(crate) fn record_delayed_trigger_scan(effects: usize, materialized: usize) {
        record(|counts| {
            counts.delayed_trigger_effects_scanned += effects;
            counts.delayed_triggers_materialized += materialized;
        });
    }

    pub(crate) fn record_combat_membership(candidates: usize, removals: usize) {
        record(|counts| {
            counts.combat_membership_candidates += candidates;
            counts.combat_membership_removals += removals;
        });
    }

    pub(crate) fn record_captured_rule_query(scanned: usize) {
        record(|counts| {
            counts.captured_rule_queries += 1;
            counts.captured_rule_effects_scanned += scanned;
        });
    }

    pub(crate) fn record_available_mana_maximum() {
        record(|counts| counts.available_mana_maximums += 1);
    }

    pub(crate) fn record_payment_node() {
        record(|counts| counts.payment_nodes_visited += 1);
    }

    pub(crate) fn record_payment_candidate() {
        record(|counts| counts.payment_candidates += 1);
    }

    pub(crate) fn record_payment_limit_exhaustion() {
        record(|counts| counts.payment_limit_exhaustions += 1);
    }

    pub(crate) fn record_payment_depth(depth: usize) {
        record(|counts| counts.payment_max_depth = counts.payment_max_depth.max(depth));
    }

    pub(crate) fn record_payment_equivalent_sources(collapsed: usize, branches_pruned: usize) {
        record(|counts| {
            counts.payment_equivalent_sources_collapsed += collapsed;
            counts.payment_branches_pruned += branches_pruned;
        });
    }

    pub(crate) fn record_payment_preference_characteristic_lookups(lookups: usize) {
        record(|counts| counts.payment_preference_characteristic_lookups += lookups);
    }

    pub(crate) fn record_programs_verified_at_load(programs: usize) {
        record(|counts| counts.programs_verified_at_load += programs);
    }

    pub(crate) fn record_resolution_abilities_verified_at_load(abilities: usize) {
        record(|counts| counts.resolution_abilities_verified_at_load += abilities);
    }

    #[cfg(test)]
    pub(crate) fn record_program_verified_during_evaluation() {
        record(|counts| counts.programs_verified_during_evaluation += 1);
    }
}

#[cfg(any(test, feature = "runtime-profiling"))]
#[path = "profile_memo.rs"]
pub(crate) mod memo;

#[cfg(any(test, feature = "runtime-profiling"))]
pub(crate) use recording::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_are_isolated_by_thread() {
        begin_transition_counts();
        record_canonical_hash();
        vizier_search::profile::record_cutoff(2);
        let other = std::thread::spawn(|| {
            begin_transition_counts();
            record_full_validation();
            vizier_search::profile::record_cutoff(1);
            finish_transition_counts()
        })
        .join()
        .expect("profiling thread");
        let current = finish_transition_counts();

        assert_eq!(
            (
                current.cutoffs,
                current.first_action_cutoffs,
                current.cutoff_actions_tried
            ),
            (1, 0, 2)
        );
        assert_eq!(
            (
                other.cutoffs,
                other.first_action_cutoffs,
                other.cutoff_actions_tried
            ),
            (1, 1, 1)
        );
        assert_eq!(current.canonical_hashes, 1);
        assert_eq!(current.full_validations, 0);
        assert_eq!(other.canonical_hashes, 0);
        assert_eq!(other.full_validations, 1);
    }
}
