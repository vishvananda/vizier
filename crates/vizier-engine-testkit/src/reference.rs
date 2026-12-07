//! The reference game: the smallest vocabulary that exercises the kernel.
//!
//! Two players, a hidden per-player deck, an owner-only hand, a public shared
//! table and a public discard pile, and a three-phase turn. It exists for the
//! kernel's tests and the contract kit's own tests. It has no cards, no
//! protocol, no host and no client, and must stay that way.

use vizier_core::PlayerId;
use vizier_engine::region::{RegionConfiguration, RegionOrder, RegionScope, VisibilityPolicy};
use vizier_engine::turn::{TurnPart, TurnStructure};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReferenceZone {
    Deck,
    Hand,
    Table,
    Discard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReferencePhase {
    Begin,
    Main,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReferenceStep {
    Draw,
    Cleanup,
}

/// One part of the reference turn.
pub type ReferenceTurnPart = TurnPart<ReferencePhase, ReferenceStep>;

/// The reference turn: a draw step, a main phase, and a cleanup step.
pub const REFERENCE_TURN: TurnStructure<ReferencePhase, ReferenceStep> = TurnStructure::new(&[
    TurnPart::new(ReferencePhase::Begin, Some(ReferenceStep::Draw)),
    TurnPart::new(ReferencePhase::Main, None),
    TurnPart::new(ReferencePhase::End, Some(ReferenceStep::Cleanup)),
]);

/// The regions one reference player owns, then the shared regions.
#[must_use]
pub fn reference_regions(player: PlayerId) -> Vec<RegionConfiguration<ReferenceZone>> {
    vec![
        RegionConfiguration {
            kind: ReferenceZone::Deck,
            scope: RegionScope::Player(player),
            order: RegionOrder::TopAtEnd,
            visibility: VisibilityPolicy::Hidden,
        },
        RegionConfiguration {
            kind: ReferenceZone::Hand,
            scope: RegionScope::Player(player),
            order: RegionOrder::Unordered,
            visibility: VisibilityPolicy::OwnerOnly,
        },
        RegionConfiguration {
            kind: ReferenceZone::Table,
            scope: RegionScope::Shared,
            order: RegionOrder::Unordered,
            visibility: VisibilityPolicy::Public,
        },
        RegionConfiguration {
            kind: ReferenceZone::Discard,
            scope: RegionScope::Player(player),
            order: RegionOrder::TopAtEnd,
            visibility: VisibilityPolicy::Public,
        },
    ]
}

#[cfg(test)]
mod tests {
    use vizier_core::{EntityId, Hash256, PlayerId};
    use vizier_engine::recipient::{CURSOR_SCHEMA, StreamScope};

    use super::*;

    #[test]
    fn the_reference_turn_meets_the_turn_contract() {
        crate::trigger_instances::observations_preserve_grant_counts_without_repeating_definitions(
        );
        crate::trigger_instances::failed_count_refuses_the_observation_batch();

        crate::continuation_suffix::nested_suffix_counts_only_unexecuted_iterations_and_rejects_invalid_progress();
        crate::voting_per_ballot::per_ballot_outcomes_preserve_minority_voter_order_and_multiplicity();
        crate::voting_per_ballot::tied_and_unanimous_ballots_execute_only_the_cast_alternatives();
        crate::voting::ballots_start_with_the_designated_voter_and_retain_public_answers();
        crate::voting::out_of_turn_invalid_and_repeated_votes_do_not_mutate_the_history();
        crate::voting::all_and_only_positive_leaders_win_and_a_tie_has_no_strict_winner();
        crate::voting::no_eligible_alternative_or_no_voters_never_invents_a_winner();
        crate::voting::extra_ballot_slots_are_ordered_and_counted_individually();
        crate::voting::retained_votes_refuse_gaps_foreign_answers_and_malformed_domains();
        crate::mode_selection::repeated_selections_preserve_cardinality_membership_and_exact_prefixes();
        crate::mode_selection::empty_and_invalid_domains_do_not_fabricate_choices();
        crate::cost_options::repeated_cost_options_preserve_each_election_and_zero_identity();
        crate::repeated_cost::tests::repeated_options_preserve_independent_choices_and_zero_election();
        crate::exclusive_designation::transfer_preserves_other_records_and_is_unique_idempotent_and_eligible();
        crate::turn::check_turn_structure(&REFERENCE_TURN);
    }

    #[test]
    fn every_reference_region_meets_the_region_contract() {
        crate::region_visibility::effective_visibility_follows_top_order_and_revocation();
        crate::hand_selection::hand_selection_buffers_choices_skips_empty_and_caps_short_hands();
        crate::hand_selection::hand_selection_refuses_foreign_duplicate_and_surplus_answers();
        crate::hand_selection::optional_hand_selection_accepts_zero_and_validates_the_full_prefix();
        crate::counter_cost::counter_payment_is_exact_across_objects_and_never_saturates();
        crate::life_change::prohibited_gains_do_not_change_totals_or_consult_overflow();
        crate::life_drain::check_life_drain_contract();
        crate::life_gain::additive_gain_contract();
        crate::attachment::check_detachment();
        crate::object_cost_threshold::check_selected_total();
        crate::search_selection::check_filtered_mandatory_selection();
        crate::object_copy::check_snapshot_before_allocation();
        crate::region_inspection::assert_inspection_contract();
        crate::exclusive_designation::acquiring_transferring_and_retaking_keep_one_holder_and_repeat_consequences();
        crate::exclusive_designation::invalid_recipients_and_storage_are_rejected_before_any_proposals();
        crate::exclusive_designation::a_failed_holder_change_cannot_propose_acquisition_consequences();
        crate::exclusive_designation::a_failed_consequence_is_returned_for_transaction_rollback();
        crate::designation_expiration::expiration_preserves_survivors_and_does_not_propose_unchanged_records();
        crate::query_aggregate::check_minimum_keys();
        crate::query_aggregate_sum::signed_total_includes_negative_values_and_refuses_overflow();
        crate::counter_designation::once_only_status_is_independent_of_counters_and_failed_proposals();
        crate::counter_move::move_requires_both_subjects_and_actual_removal();
        crate::remove_all_counters::removes_each_counter_kind_once_in_stable_order();
        crate::remove_all_counters::unavailable_subject_is_unchanged();
        crate::counter_state::counters_replace_only_actual_protected_transitions();
        crate::designation::assert_unique_insertion_contract();
        for configuration in reference_regions(PlayerId(1)) {
            crate::region::check_region_configuration(&configuration);
        }
    }

    #[test]
    fn a_reference_viewer_meets_the_projection_contract() {
        crate::projection::check_projection_contract(
            PlayerId(1),
            &[EntityId::from_parts(3, 1), EntityId::from_parts(4, 1)],
        );
    }

    #[test]
    fn a_reference_stream_meets_the_cursor_contract() {
        crate::continuation_work::active_suffixes_and_remaining_iterations_are_priced_once();
        crate::continuation_work::invalid_positions_missing_paths_and_overflow_refuse_a_bound();
        crate::recipient::check_cursor_contract(StreamScope {
            session: [5; 16],
            recipient: PlayerId(1),
            rules: Hash256([1; 32]),
            content: Hash256([2; 32]),
            schema: CURSOR_SCHEMA,
        });
    }
}
