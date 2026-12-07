#[path = "aura_event_packet_tests.rs"]
mod aura_event_packet;

#[path = "execute_attached_aura_packet.rs"]
mod attached_aura_packet;

use super::{ActionStatus, CaseCategory, Driver, execute_fixture, outcome_status};
use crate::{
    ComplianceErrorKind, build_fixture, compile_fixture_pack, elaborate_input, parse_input,
};
use vizier_magic::state::BoundaryStage;
use vizier_magic::state::{MagicEventKind, ObjectReference, ObjectRole, TypedValue};
use vizier_magic::{MagicOutcome, PendingWork};
use vizier_protocol::vizier::test::compliance::v1 as proto;

#[path = "execute_channel_tests.rs"]
mod channel;

#[path = "execute_game_control_tests.rs"]
mod game_control;

#[path = "execute_rebound_tests.rs"]
mod rebound;

#[path = "execute_replay_tests.rs"]
mod replay;

#[path = "execute_keyword_tests.rs"]
mod keyword;

#[path = "execute_schedule_tests.rs"]
mod schedule;

#[path = "execute_schedule_scope_tests.rs"]
mod schedule_scope;

#[path = "execute_continuous_tests.rs"]
mod continuous;

#[path = "execute_distribution_tests.rs"]
mod distribution;

#[path = "execute_filtered_search_tests.rs"]
mod filtered_search;

#[path = "execute_attached_land_tests.rs"]
mod attached_land;

#[path = "combat_damage_card_tests.rs"]
mod combat_damage_cards;
#[path = "execute_targeted_tap_grant_tests.rs"]
mod targeted_tap_grant;
#[path = "execute_trigger_target_sequence_tests.rs"]
mod trigger_target_sequence;

const BOLT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/01-life/bolt-damages-player.mtg"
));
const LAND: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/02-casting/cannot-cast-land.mtg"
));
const DRAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/05-effects/target-player-draws-cards.mtg"
));
const MASS_DESTROY: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/05-effects/destroy-all-lands.mtg"
));
const PAID_MANA_ILLEGAL: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/04-mana/paid-mana-ability-cannot-pay.mtg"
));
const ATTACHED_REGENERATION: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/2ED/regeneration-aura-regenerates-creature.mtg"
));
const ADDITIONAL_SACRIFICE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/04-mana/additional-sacrifice-pays-mana-value.mtg"
));
const ACTIVATED_ADDITIONAL_SACRIFICE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/ATQ/atog.mtg"
));
const UPKEEP_SACRIFICE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/07-turn/upkeep-sacrifices-another-creature.mtg"
));
const CHOSEN_DISCARD: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/05-effects/activated-chosen-discard.mtg"
));
const LOOK_AT_HAND: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/05-effects/activated-look-at-hand.mtg"
));
const LIBRARY_SEARCH: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/05-effects/searches-library-to-hand-then-shuffles.mtg"
));
const TARGETED_ATTACK_DESTROY: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/03-combat/targeted-attack-destroys-nonattacker.mtg"
));
const CHOSEN_PLAYER_HAND_DAMAGE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/07-turn/chosen-player-upkeep-hand-damage.mtg"
));
const PENDING_TRIGGER_TARGET: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/07-turn/upkeep-recopy-targets-then-optionally-copies.mtg"
));

const ISLAND_SANCTUARY_REPLACEMENT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/05-effects/optional-draw-step-draw-replacement.mtg"
));
const TIME_VAULT_REPLACEMENT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/07-turn/optional-prospective-turn-replacement.mtg"
));
const LIBRARY_OF_LENG_REPLACEMENT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/05-effects/effect-discard-may-topdeck.mtg"
));
const LICH_REPLACEMENT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/05-effects/life-gain-replaced-with-draws.mtg"
));

fn run(source: &str) -> CaseCategory {
    let parsed = parse_input(source, "case.mtg").expect("parse");
    let pack = compile_fixture_pack(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    execute_fixture(fixture, &input)
        .expect("execute")
        .report
        .category
}

fn next_semantic_action(input: &proto::ComplianceInput) -> Option<&proto::action::Kind> {
    input
        .actions
        .iter()
        .skip(1)
        .find(|action| !matches!(action.kind, Some(proto::action::Kind::Runner(_))))
        .and_then(|action| action.kind.as_ref())
}

#[test]
fn internal_work_yield_is_not_a_compliance_action_result() {
    crate::trample_lord_packet_review_tests::nettle_bonus_expires_at_cleanup();
    crate::trample_lord_packet_review_tests::hermit_vanishing_removes_the_squirrel_bonus_when_the_source_leaves();
    crate::prowl_packet_tests::throng_damage_tokens_and_extra_turn_agree_through_recipient_roots();
    crate::spectacle_foundation_tests::near_miss_prefixes_are_legal_before_the_cost_refusal();
    crate::corpus_static_trigger_packet_tests::assert_packet_behavior();
    crate::flying_composition_packet_tests::heir_limit_is_enforced_before_transform_and_instances_are_independent();

    // Real card commands must likewise report their final rules result, with
    // no earlier setup rejection disguising a passing illegal case.
    crate::cycling_packet_tests::assert_packet_behavior();
    crate::legendary_static_packet_tests::assert_packet_behavior();
    let Err(error) = outcome_status(&MagicOutcome::WorkYield(PendingWork {
        stage: BoundaryStage::StateBasedActions,
        completed_iterations: 1,
        completed_slices: 1,
    })) else {
        panic!("public engine submission must hide work yields");
    };

    assert_eq!(error.kind(), ComplianceErrorKind::EngineFault);
    assert_eq!(
        error.to_string(),
        "engine submit exposed internal work yield"
    );
}

// The composed mutant class admission ran for Malcator's Watcher on
// 2026-10-28: flying is removed, so the block is legal, both creatures die
// and the dies trigger draws from A's empty library. A loses at state-based
// actions in the combat damage step, so the case ends there.
const BLOCKED_ATTACKER_DRAWS_FROM_EMPTY_LIBRARY: &str = r#"compliance = 3;
id = "foundation.class_mutation.flying_rejects_ground_blocker_without_flying_with_dies_draw";
case = "Composed mutant: the generic subject of a class template without flying, with dies-draw";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:3", "combat", "flying", "illegal", "class-template"];
covers = ["509.1b", "702.9a", "702.9b"];

definitions {
  card @flyer {
    name = "Generic Two Two Flyer";
    colors = [blue];
    types = [creature];
    power = 2;
    toughness = 2;
    abilities { trigger source_dies effect draw_cards source_controller 1; }
  }
  card @ground_blocker {
    name = "Generic Ground Blocker";
    colors = [green];
    types = [creature];
    power = 2;
    toughness = 2;
    abilities { keyword horsemanship; }
  }
}

state {
  card @flyer as $flyer {
    owner = A; controller = A; zone = battlefield;
    controlled_since = before_current_turn;
  }
  card @ground_blocker as $ground_blocker {
    owner = B; controller = B; zone = battlefield;
    controlled_since = before_current_turn;
  }
}

actions {
  A attack [$flyer] at B hold;
  B block [$ground_blocker -> $flyer];
}
"#;

#[test]
fn a_game_that_ends_in_combat_is_the_combat_outcome() {
    crate::upkeep_token_packet_review_tests::created_fish_rejects_an_otherwise_legal_blocker();
    crate::combat_draw_packet_review_tests::canonical_combat_draw_cards_cover_every_printed_clause(
    );

    crate::activated_corpus_review_tests::blocking_restrictions_have_exact_scope_payment_timing_and_duration();
    let compiler = crate::CasePackCompiler::new().unwrap();
    let parsed = parse_input(
        BLOCKED_ATTACKER_DRAWS_FROM_EMPTY_LIBRARY,
        "composed-mutant.mtg",
    )
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, CaseCategory::Legal);
}

#[test]
fn bolt_executes_and_land_cast_is_rules_illegal() {
    crate::charm_packet_review_tests::fever_haste_power_damage_and_wizard_restriction();
    crate::tap_splicer_packet_review_tests::tap_cost_accepts_self_and_new_creatures_but_rejects_ineligible_payments();
    crate::tap_splicer_packet_review_tests::opposition_targets_all_three_types_on_either_side_but_not_enchantments_or_players();
    crate::tap_splicer_packet_review_tests::gardens_requires_mana_main_phase_controller_turn_and_empty_stack();

    crate::cast_token_transform_packet_tests::spell_filters_counts_and_trigger_resolution_are_exact(
    );
    crate::snow_activation_packet_tests::snow_activations_refuse_ordinary_mana_and_invalid_targets(
    );
    crate::corpus_permanent_packet_review_tests::parsed_destruction_foundations_cover_target_types_costs_and_turn_restriction();
    crate::corpus_permanent_packet_review_tests::bramblecrush_excludes_every_creature_and_accepts_other_permanent_types();
    crate::corpus_permanent_packet_review_tests::void_rend_excludes_lands_but_not_creatures_or_friendly_permanents();
    crate::corpus_permanent_packet_review_tests::vona_restricts_turn_targets_tapping_and_life_but_allows_combat_activation();
    crate::prowl_packet_tests::morsel_loss_gain_and_conditional_draw_agree_through_recipient_roots(
    );
    crate::player_hexproof_foundation_tests::player_hexproof_targeting_foundations_cross_both_boundaries();
    crate::deck_copies_foundation_tests::permissions_and_scaled_counts_match_on_both_recipient_paths();
    crate::hellbent_activation_packet_tests::megaliths_requires_empty_hand_and_pays_tap_and_red();
    crate::hellbent_activation_packet_tests::megaliths_any_target_and_refill_after_activation();
    crate::hellbent_activation_packet_tests::monk_shields_any_target_and_unused_shield_expires();
    crate::hellbent_activation_packet_tests::admirer_ward_ignores_own_spells_and_counters_repeat_persist();

    crate::fuse_foundation_tests::assert_half_selection();
    crate::bounce_regeneration_packet_tests::cantrip_resolution_boundaries();
    crate::bounce_regeneration_packet_tests::catalog_target_and_split_second_restrictions();
    crate::pump_scry_packet_tests::illegal_and_departing_targets_prevent_scry();
    crate::splice_other_cost_tests::exile_splice_refuses_wrong_graveyard_zone_count_duplicate_and_host();
    crate::splice_other_cost_tests::return_and_life_splice_refuse_ineligible_payments_and_targets();
    crate::splice_soulshift_packet_tests::spliced_and_ordinary_targets_obey_the_card_filters();
    crate::splice_soulshift_packet_tests::arcane_splice_rejects_non_arcane_hosts_for_each_assigned_card();
    crate::splice_soulshift_packet_tests::every_assigned_splice_pays_its_exact_cost_in_addition_to_the_host();
    crate::commander_foundation_tests::permissions_and_near_misses_roundtrip_for_both_recipients();
    crate::combat_investigate_packet_tests::unearth_enforces_cost_timing_and_departure();
    crate::combat_investigate_packet_tests::investigate_riders_pay_for_clues_and_recheck_targets();
    crate::combat_investigate_packet_tests::temporary_investigate_riders_expire_at_cleanup();
    crate::landwalk_packet_tests::tap_activations_enforce_target_payment_and_tap_costs();

    crate::madness_card_packet_tests::madness_targeted_spells_enforce_types_colors_and_aura_departure();
    crate::flying_regeneration_packet_tests::locust_untap_limit_is_per_instance_and_resets_on_opponents_turn();
    crate::flying_scry_packet_tests::sphinx_shroud_refuses_both_players_spells_and_abilities();
    super::food_life_adventure_packet_tests::vastwood_targets_any_creature_and_refuses_a_noncreature_or_tapped_mana_source();

    crate::haste_card_packet_tests::sparkmage_covers_all_targets_and_cannot_reuse_tap_cost();
    crate::haste_card_packet_tests::sorcerer_covers_all_targets_and_cannot_reuse_tap_cost();
    crate::hybrid_keyword_packet_tests::ward_ignores_own_spells_and_counters_opponents_abilities();
    crate::flashback_adventure_packet_tests::burning_oil_rejects_idle_creatures_and_players();
    crate::flying_composition_packet_tests::death_investigates_only_on_death_and_the_clue_can_be_spent();
    crate::flying_upkeep_packet_tests::sapphire_leech_requires_blue_for_its_controller_only_and_stacks();
    crate::flying_upkeep_packet_tests::phased_out_permanent_target_refusal_foundation();
    crate::flying_activation_card_packet_tests::pingers_cover_all_admitted_any_target_domains_and_pay_each_tap();
    crate::surveyed_land_packet_tests::akoum_back_enters_tapped_and_trample_assigns_only_excess_to_player();
    crate::exalted_mana_packet_tests::oasis_mana_amount_colors_tap_cost_and_exert_duration_are_distinct();
    crate::escape_exalted_packet_tests::escape_auras_require_exact_other_cards_mana_and_creature_targets();
    crate::escape_exalted_packet_tests::catalog_activations_enforce_costs_target_domains_and_shroud_scope();
    crate::subtype_pump_tests::knight_target_pump_rejects_a_nonknight_creature();
    crate::cantrip_packet_tests::illegal_targets_reject_the_entire_cantrip();
    crate::cantrip_packet_tests::departing_targets_prevent_the_cantrip_draw();
    crate::reviewed_card_packet_tests::modal_lands_enter_tapped_before_any_untap_or_mana_payment();
    crate::reviewed_card_packet_tests::jwari_requires_exactly_one_from_the_target_spells_controller(
    );
    super::zone_move_pair_tests::fixed_target_return_requires_two_distinct_targets();
    crate::targeted_removal_packet_tests::assert_catalog_target_contracts();
    crate::cycling_packet_tests::flying_and_hexproof_apply_to_the_catalog_creatures();
    crate::defender_keyword_packet_tests::caryatid_hexproof_allows_its_controller_and_rejects_opponents();

    crate::activated_prevention_packet_tests::assert_catalog_activation_contracts();
    targeted_tap_grant::bounded_tap_cases_reject_only_the_illegal_activation();
    let compiler = crate::CasePackCompiler::new().unwrap();
    for (source, expected) in [
        (BOLT, CaseCategory::Legal),
        (LAND, CaseCategory::Illegal),
        (PAID_MANA_ILLEGAL, CaseCategory::Illegal),
    ] {
        let parsed = parse_input(source, "casting.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack).unwrap();
        assert_eq!(
            execute_fixture(fixture, &input).unwrap().report.category,
            expected
        );
    }
    combat_damage_cards::rejects_noncombat_targets(&compiler);
}

#[test]
fn chosen_player_entry_choice_drives_upkeep_hand_damage() {
    crate::aura_corpus_review_tests::upkeep_auras_obey_controller_and_cumulative_payment();

    crate::corpus_token_return_packet_tests::dowser_prowess_expires_and_return_rejects_wrong_types_owners_and_zones();
    crate::tap_splicer_packet_review_tests::exarch_modes_change_only_the_chosen_stat_and_expire_at_cleanup();
    crate::tap_splicer_packet_review_tests::exarch_requires_one_mode_and_a_creature_target_but_can_target_itself();
    crate::tap_splicer_packet_review_tests::created_golems_receive_each_splicer_grant_immediately();

    crate::cast_token_transform_packet_tests::creature_cases_agree_through_player_view();
    crate::prowl_packet_tests::foundation_blocked_agrees_through_recipient_roots();
    crate::entry_reduction_packet_tests::entry_reductions_have_exact_amounts_and_opponent_creature_targets();
    crate::entry_reduction_packet_tests::soultether_counts_only_other_controlled_creatures_and_each_own_upkeep();

    crate::token_improvise_packet_tests::deranged_hermit_echo_decline_and_global_squirrel_bonus();

    crate::entry_token_packet_tests::aspirant_filters_entries_stacks_and_expires();
    crate::alliance_entry_packet_tests::entry_filters_and_each_exact_payoff_use_the_canonical_cards(
    );
    crate::alliance_entry_packet_tests::east_wind_avatar_rejects_a_ground_blocker_and_accepts_reach(
    );
    crate::flying_composition_packet_tests::saga_first_two_chapters_target_only_friendly_creatures_and_return_is_fresh();
    crate::flying_restriction_packet_tests::dirigible_untap_is_optional_costs_four_and_is_source_local();
    crate::flying_upkeep_packet_tests::upkeep_payment_is_required_again_on_the_next_controller_upkeep();
    // Also exercise numeric choices on entry counters during the controller's upkeep.
    crate::echo_clockwork_packet_tests::steed_entry_combat_and_upkeep_choices();
    crate::echo_clockwork_packet_tests::swarm_entry_combat_and_upkeep_choices();
    crate::echo_clockwork_packet_tests::steed_rejects_artifact_creatures_but_allows_other_blockers(
    );
    crate::echo_clockwork_packet_tests::swarm_rejects_walls_but_allows_other_blockers();
    crate::echo_clockwork_packet_tests::steed_activation_requires_its_controllers_upkeep_even_when_x_is_zero();
    crate::echo_clockwork_packet_tests::swarm_activation_requires_its_controllers_upkeep_even_when_x_is_zero();

    crate::entry_creature_packet_tests::assert_entry_creature_contract();
    assert_eq!(run(CHOSEN_PLAYER_HAND_DAMAGE), CaseCategory::Legal);
}

#[test]
fn lieutenant_cases_agree_through_both_recipients() {
    crate::lieutenant_foundation_tests::assert_exemplars();
    crate::lieutenant_foundation_tests::assert_boundary();
    crate::lieutenant_foundation_tests::assert_suite();
}

#[test]
fn optional_replacements_use_boolean_general_choices() {
    crate::combat_draw_packet_review_tests::optional_combat_draw_can_be_declined_for_each_creature(
    );

    crate::aura_attachment_foundation_tests::draw_and_life_instructions_preserve_rules_order();
    crate::sorcerer_role_foundation_tests::entry_paid();
    crate::sorcerer_role_foundation_tests::entry_declined();
    crate::sorcerer_role_foundation_tests::draw_without_target();
    crate::aura_counter_damage_packet_tests::source_shield_ignores_other_recipients_and_consumes_one_event();
    crate::death_counter_packet_tests::disguise_cost_face_down_ward_and_face_up_death();

    crate::prowl_packet_tests::foundation_earwig_squad_payoff_agrees_through_recipient_roots();
    crate::assist_extort_packet_review_tests::dragon_engine_hand_reset_is_optional_and_requires_graveyard_entry();
    crate::kicked_entry_foundation_tests::conditional_fear_applies_at_entry_and_is_lost_on_reentry(
    );
    crate::kicked_entry_foundation_tests::counters_are_present_at_entry_only_for_kicked_spells();
    crate::dredge_foundation_tests::dredge_foundations_agree_through_player_view();
    crate::dredge_foundation_tests::dredge_exemplars_agree_through_player_view();
    crate::flying_static_packet_tests::stoic_angel_limits_both_players_only_while_present();
    crate::surveyed_land_packet_tests::urabrask_haste_and_tapped_entry_follow_controller_and_live_source();
    assert_eq!(run(ISLAND_SANCTUARY_REPLACEMENT), CaseCategory::Legal);
    assert_eq!(run(TIME_VAULT_REPLACEMENT), CaseCategory::Legal);
}

#[test]
fn discard_placement_uses_an_ordered_object_list() {
    crate::aura_masticore_packet_review_tests::damage_costs_regeneration_and_upkeep_choices();
    crate::aura_attachment_foundation_tests::granted_upkeep_discard_and_enchant_domain();
    crate::activated_corpus_review_tests::copies_enforce_controller_type_zone_cost_and_optional_targets();
    crate::prowl_packet_tests::foundation_faerie_agrees_through_recipient_roots();
    crate::madness_card_packet_tests::madness_discard_exiles_and_decline_returns_each_card_to_graveyard();
    let parsed = parse_input(LIBRARY_OF_LENG_REPLACEMENT, "discard-placement.mtg").expect("parse");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Hymn to Tourach",
        "Library of Leng",
        "Mountain",
        "Urza's Bauble",
    ])
    .expect("compiler");
    let pack = compiler.compile_fixture(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed = execute_fixture(fixture, &input).expect("execute");
    assert_eq!(executed.report.category, CaseCategory::Legal);
    assert!(executed.report.replay_checked);
}

#[test]
fn upkeep_trigger_order_and_group_ordinals_use_the_existing_choice_action() {
    crate::upkeep_token_packet_review_tests::each_upkeep_uses_each_sources_controller_and_survives_departure();
    crate::combat_draw_packet_review_tests::myriad_copies_keep_optional_draw_and_expire_at_end_of_combat();

    crate::attached_return_packet_tests::mark_waits_for_its_controllers_upkeep();
    crate::attached_token_packet_tests::granted_upkeep_uses_creature_controller_on_both_upkeeps();
    crate::attached_token_packet_tests::identical_upkeep_grants_each_trigger_on_both_upkeeps();
    crate::aura_corpus_review_tests::harness_enchant_colors_and_declined_upkeep_are_exact();
    crate::aura_death_corpus_review_tests::inevitable_end_creature_controller_upkeep();
    crate::aura_death_corpus_review_tests::demonic_appetite_upkeep_and_pump();
    crate::aura_death_corpus_review_tests::granted_upkeep_requires_creature_controller_choice();
    crate::aura_death_corpus_review_tests::granted_upkeep_cannot_be_declined();
    crate::aura_death_corpus_review_tests::granted_upkeep_allows_sacrificing_enchanted_creature();

    crate::execute::assert_sequential_cast_modes_consume_distinct_groups();
    super::sneak_modal_tests::verify_modal_cost_elections();
    super::modal_keyword_packet_tests::verify_packet();
    crate::sorcerer_role_foundation_tests::canonical_spellbook_vendor();
    crate::sorcerer_role_foundation_tests::reflexive_paid();
    crate::sorcerer_role_foundation_tests::reflexive_declined();
    crate::aura_counter_damage_packet_tests::optional_upkeep_counter_can_be_declined();

    super::variable_continuation::tests::tribute_foundations_agree_through_both_views();
    crate::prowl_packet_tests::foundation_goblin_agrees_through_recipient_roots();
    crate::fading_foundation_tests::generic_fading_foundation_cases_match_through_both_recipients();

    crate::landwalk_packet_tests::kataki_grants_each_artifact_its_own_controller_upkeep_payment();

    crate::content::job_select_tests::entry_survives_both_recipient_roots();
    crate::flying_upkeep_packet_tests::upkeep_payment_can_be_declined_and_rejects_wrong_player_or_insufficient_mana();
    crate::flying_haste_packet_tests::unearth_end_step_departure_and_timing_use_the_catalog_ability(
    );

    trigger_target_sequence::ordered_targeted_triggers_retain_each_decision();
    // Exercise the catalog compositions through the same typed choice boundary.
    crate::echo_clockwork_packet_tests::mountainwalk_rejects_only_after_echo_and_allows_blocks_without_a_mountain();
    crate::echo_clockwork_packet_tests::shroud_rejects_only_after_echo_and_also_protects_against_its_controller();
    crate::echo_clockwork_packet_tests::troll_pays_echo_then_regenerates_or_declines_echo();
    crate::echo_clockwork_packet_tests::cradle_guard_pays_its_mana_echo_or_is_sacrificed_before_combat();
    crate::echo_clockwork_packet_tests::headliner_echo_can_be_declined_without_discarding();
    crate::echo_clockwork_packet_tests::surger_echo_can_be_declined_without_sacrificing_lands();
    crate::echo_clockwork_packet_tests::sacrifice_payment_cancellation_requires_its_decision_authority();
    crate::echo_clockwork_packet_tests::cleanup_discard_remains_mandatory();
    crate::echo_clockwork_packet_tests::headliner_echo_is_due_once_after_control_begins();
    crate::echo_clockwork_packet_tests::surger_echo_is_due_once_after_control_begins();
    crate::echo_clockwork_packet_tests::surger_cannot_pay_two_lands_with_one_land_and_a_creature();
    let combat = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/03-combat/nonblack-combat-delayed-destruction.mtg"
    ));
    assert_eq!(run(combat), CaseCategory::Legal);

    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets/ATQ/tetravus-create-first.mtg"
    ));
    assert_eq!(run(source), CaseCategory::Legal);
    for invalid in ["ordered [1]", "ordered [1, 1]", "ordered [1, 3]"] {
        assert_eq!(
            run(&source.replace("ordered [2, 1]", invalid)),
            CaseCategory::Illegal
        );
    }
    assert_eq!(
        run(&source.replace(
            "A choose for $tetra choice 0 = ordered",
            "B choose for $tetra choice 0 = ordered",
        )),
        CaseCategory::Illegal
    );
}

#[test]
fn lich_abilities_use_the_portable_text_grammar() {
    crate::upkeep_token_packet_review_tests::lackey_enforces_self_exile_payment_zone_and_sorcery_timing();

    crate::prowl_packet_tests::foundation_hybrid_cost_agrees_through_recipient_roots();
    crate::player_hexproof_foundation_tests::teyo_and_leyline_protect_players_through_both_boundaries();
    crate::surveil_equipment_mana_packet_tests::fanatic_mana_threshold_checks_controller_power_tapping_and_summoning_sickness();
    crate::surveil_equipment_mana_packet_tests::fanatic_eternalize_requires_graveyard_sorcery_timing_and_full_payment();
    crate::threshold_evasion_packet_tests::waterbend_payments_repeat_and_only_work_during_your_turn(
    );
    crate::threshold_evasion_packet_tests::calmer_requires_green_tap_sacrifice_and_an_enchantment_target();

    crate::defender_packet_tests::assert_defender_activation_contracts();
    assert_eq!(run(LICH_REPLACEMENT), CaseCategory::Legal);
}

#[test]
fn targeted_attack_destroys_a_creature_that_could_not_attack() {
    crate::tap_splicer_packet_review_tests::wing_flying_filters_subtype_controller_and_expires_with_source();
    crate::tap_splicer_packet_review_tests::sensor_vigilance_filters_subtype_and_controller();
    crate::tap_splicer_packet_review_tests::maul_trample_requires_golem_subtype_and_living_source();
    crate::tap_splicer_packet_review_tests::opposing_golems_do_not_gain_maul_trample();

    crate::corpus_snow_ward_packet_tests::mouth_of_ronom_requires_snow_tap_sacrifice_and_a_creature_target();
    crate::prowl_packet_tests::foundation_latchkey_faerie_payoff_agrees_through_recipient_roots();
    crate::assist_extort_packet_review_tests::bring_down_rejects_power_below_four();
    crate::fuse_foundation_tests::assert_targeted_bodies();
    crate::madness_card_packet_tests::madness_gorgers_attack_only_when_able_and_sorcery_casts_on_opponents_turn();
    crate::flying_activation_card_packet_tests::sunchaser_requires_attack_only_when_able();
    crate::myriad_foundation_tests::generic_myriad_proofs_agree_through_player_view_and_checkpoints(
    );
    crate::bushido_packet_tests::battle_mad_ronin_requires_attack_only_when_able();
    crate::restricted_destruction_card_tests::catalog_destruction_enforces_each_target_restriction(
    );
    super::goad_tests::attack_trigger_target_choice_resumes_after_attack_declaration();
    let parsed = parse_input(TARGETED_ATTACK_DESTROY, "targeted-attack.mtg").expect("parse");
    let pack = compile_fixture_pack(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed = execute_fixture(fixture, &input).expect("execute");
    let target = executed.lineages["target"];
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    let events = executed
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .collect::<Vec<_>>();
    let destroyed = events
        .iter()
        .find_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => batch
                .transitions
                .iter()
                .find(|transition| transition.last_known.object.provenance.lineage == target)
                .map(|transition| transition.old_object),
            _ => None,
        })
        .expect("target destruction");
    let captured_effects = events
        .iter()
        .filter(|event| {
            matches!(
                &event.kind,
                MagicEventKind::EffectCreated(effect)
                    if effect.captured.first()
                        == Some(&TypedValue::Object(ObjectReference::Live(destroyed)))
            )
        })
        .count();
    assert_eq!(captured_effects, 2);
}

#[test]
fn attached_regeneration_resolves_through_the_production_relation() {
    crate::aura_masticore_packet_review_tests::linked_exile_and_conditional_cleanup_boundaries();
    crate::aura_attachment_foundation_tests::land_replacement_sacrifice_duration_and_instances();
    crate::threshold_aura_packet_tests::regeneration_grants_require_the_printed_color_and_disappear_with_the_aura();
    aura_event_packet::card_and_foundations(2);
    crate::cast_token_transform_packet_tests::transform_and_pump_enforce_printed_colored_costs();
    crate::snow_activation_packet_tests::regeneration_shields_are_consumed_and_can_be_activated_while_tapped();
    crate::prowl_packet_tests::foundation_morsel_theft_payoff_agrees_through_recipient_roots();
    crate::bounded_flying_activation_packet_tests::regeneration_targets_costs_and_one_shot_shields(
    );
    crate::licid_foundation_tests::exemplars_agree_through_serialized_player_views();
    crate::kicker_mayhem_packet_review_tests::regeneration_consumes_one_shield_per_destruction();
    crate::rebound_regeneration_packet_tests::asceticism_regenerates_and_hexproof_rejects_only_opponents();
    crate::flying_regeneration_packet_tests::regeneration_life_and_colored_mana_costs_are_required(
    );
    crate::flying_regeneration_packet_tests::regeneration_shields_are_single_use_and_multiple_activations_stack();
    crate::flying_regeneration_packet_tests::pteron_targets_any_artifact_but_not_nonartifacts();
    crate::flying_regeneration_packet_tests::unused_regeneration_shields_expire_at_cleanup();
    crate::flying_haste_packet_tests::artisan_front_haste_both_payments_and_sorcery_restriction();
    crate::exalted_mana_packet_tests::duty_bound_regeneration_pays_exact_cost_consumes_one_shield_and_expires();
    crate::bushido_buyback_packet_tests::isao_regenerates_only_samurai_including_itself_and_opponents();
    crate::bushido_buyback_packet_tests::regeneration_requires_mana_and_life_and_replaces_only_one_destruction();
    let parsed = parse_input(ATTACHED_REGENERATION, "attached-regeneration.mtg")
        .expect("parse attached regeneration");
    let pack = compile_fixture_pack(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed = execute_fixture(fixture, &input).expect("execute");

    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report.diagnostic
    );
    attached_land::control_of_the_enchanted_land_moves_to_the_aura_controller();
    attached_land::the_aura_cannot_enchant_a_permanent_that_is_not_a_land();
    attached_land::enchanting_an_own_land_keeps_its_controller();
}

#[test]
fn equipment_payments_and_repeated_attachment_changes_follow_the_relation() {
    crate::aura_masticore_packet_review_tests::equip_cost_timing_and_attachment_lifetime();
    crate::combat_attachment_packet_review_tests::equipment_costs_targets_timing_and_haste_are_enforced();
    crate::combat_attachment_packet_review_tests::mask_defender_and_attachment_movement_are_not_global();

    crate::aura_attachment_foundation_tests::player_rivalry_capture_optional_choice_and_planeswalker_exclusion();
    crate::aura_packet_foundation_tests::equipment_control_and_repeated_granted_triggers_use_their_own_sources();
    crate::attached_token_packet_tests::attack_counters_count_other_auras_and_equipment();
    crate::attached_token_packet_tests::attack_counters_survive_host_departure();
    crate::attached_token_packet_tests::attachment_counter_grant_excludes_only_itself();

    aura_event_packet::card_and_foundations(1);
    crate::prowl_packet_tests::foundation_noncombat_agrees_through_recipient_roots();

    crate::licid_foundation_tests::mana_variants_and_paid_endings_agree_through_serialized_player_views();
    crate::content::job_select_tests::monk_fist_entry_and_equip_use_issued_recipient_actions();
    crate::equipment_keyword_packet_tests::bonuses_follow_repeated_equip_and_source_departure();
    crate::equipment_keyword_packet_tests::equip_requires_exact_payment_controlled_creature_and_sorcery_timing();
}

#[test]
fn attached_auras_enforce_targets_and_granted_restrictions() {
    crate::aura_corpus_review_tests::tower_restricts_combat_and_all_activated_abilities();
    crate::aura_corpus_review_tests::pillory_rejects_attack_and_block_only_while_attached();

    crate::aura_masticore_packet_review_tests::land_and_color_enchant_restrictions_and_untap_boundaries();
    crate::combat_attachment_packet_review_tests::aura_flying_and_first_strike_depend_on_the_attachment();
    crate::aura_death_corpus_review_tests::angelic_destiny_combat_and_return();
    crate::aura_death_corpus_review_tests::tall_as_a_beanstalk_reach_and_types();
    crate::aura_death_corpus_review_tests::guardian_zendikon_animation_and_return();

    crate::attached_return_packet_tests::death_returns_do_not_trigger_on_exile_or_another_creature(
    );
    crate::attached_aura_review_tests::assert_contract();
    crate::aura_packet_foundation_tests::attachment_departure_and_blocked_damage_agree_through_recipients();
    crate::aura_packet_foundation_tests::noncombat_damage_does_not_trigger_and_pending_artifact_damage_uses_lki();
    crate::aura_token_packet_tests::removing_the_grant_before_the_step_prevents_both_triggers();
    crate::aura_token_packet_tests::copy_uses_copiable_values_and_does_not_target();
    crate::aura_event_packet_review_tests::assigned_auras_agree_through_both_recipient_views();
    crate::attached_token_packet_tests::entry_tap_untap_suppression_and_unblockable_fish_are_paired(
    );
    crate::attached_token_packet_tests::sacrifice_does_not_trigger_on_opponents_upkeep();

    aura_event_packet::card_and_foundations(3);
    crate::aura_rule_foundation_tests::live_creature_count_and_subtype_condition();
    crate::sorcerer_role_foundation_tests::attack_scry_and_other_attacker_near_miss();
    crate::sorcerer_role_foundation_tests::host_controller();
    crate::sorcerer_role_foundation_tests::replaced();
    crate::aura_packet_review_tests::moon_replaces_each_allowed_type_and_removes_the_original_mana_ability();
    crate::aura_packet_review_tests::embrace_grants_both_benefits_to_a_land_creature_and_loses_the_grant_on_departure();
    crate::aura_counter_damage_packet_tests::nearby_cost_blocker_and_target_choices_are_rejected();

    crate::corpus_token_return_packet_tests::weirding_wood_makes_each_single_color();
    crate::corpus_token_return_packet_tests::weirding_wood_only_enchants_lands_and_grant_ends_on_departure();
    crate::flash_cleanup_foundation_tests::mystic_veil_agrees_through_both_recipients();

    crate::prowl_packet_tests::foundation_normal_cost_agrees_through_recipient_roots();
    crate::outlast_enlist_packet_review_tests::pious_interdiction_restricts_only_its_host_until_departure();
    crate::licid_foundation_tests::targeting_payment_and_removed_activation_refusals_agree_through_player_views();
    crate::assist_extort_packet_review_tests::captured_by_lagacs_rejects_combat_and_invalid_support_targets();

    crate::rebound_regeneration_packet_tests::aura_regeneration_preserves_attachment_and_sacrifice_contracts();
    crate::threshold_evasion_packet_tests::auras_use_the_aura_controllers_threshold_and_grant_keywords();

    crate::flash_aura_centaur_packet_tests::flash_auras_reject_noncreatures_and_end_with_the_source(
    );
    crate::flash_aura_centaur_packet_tests::bonds_does_not_tap_its_host_or_prevent_spell_untapping(
    );
    crate::aura_split_second_packet_tests::ink_requires_controller_mana_and_discard_and_skips_only_normal_untap();
    crate::aura_split_second_packet_tests::net_grants_both_keywords_and_rejects_attacks_and_noncreatures();
    crate::aura_split_second_packet_tests::indestructibility_protects_any_permanent_but_not_zero_toughness();
}

#[test]
fn attached_aura_effects_preserve_entry_and_continuation_behavior() {
    crate::combat_attachment_packet_review_tests::bestow_modes_payment_and_host_departure_preserve_creature_identity();
    crate::aura_death_corpus_review_tests::false_demise_opponents_creature_return();
    crate::aura_death_corpus_review_tests::unhallowed_pact_opponents_creature_return();

    crate::attached_return_packet_tests::gift_returns_only_at_the_end_step_and_attaches_again();
    crate::aura_attachment_foundation_tests::player_truce_step_and_bidirectional_combat();
    crate::corpus_packet_review_tests::canonical_cards_and_restrictions_agree_through_recipients();
    crate::aura_packet_foundation_tests::parsed_aura_foundations_run_natively();
    crate::aura_packet_foundation_tests::parsed_aura_foundations_agree_through_recipients();
    crate::aura_token_packet_tests::opposing_controllers_keep_granted_and_aura_triggers_distinct();
    crate::aura_token_packet_tests::a_granted_trigger_survives_removal_of_its_granting_aura();
    crate::aura_token_packet_tests::pending_copy_uses_resolution_time_attachment_and_last_known_source(
    );
    crate::aura_token_packet_tests::copy_repeats_once_per_controller_upkeep();
    crate::attached_token_packet_tests::sacrifice_and_token_use_aura_controller();
    crate::attached_token_packet_tests::sacrifice_still_creates_when_the_creature_leaves();
    crate::attached_token_packet_tests::entry_token_survives_its_aura();
}

#[test]
fn attached_aura_foundations_and_reviews_replay_through_recipients() {
    aura_event_packet::card_and_foundations(0);
    crate::aura_rule_foundation_tests::chosen_color_mana_uses_each_source_and_the_lands_controller(
    );
    crate::sorcerer_role_foundation_tests::canonical_unassuming_sage();
    crate::sorcerer_role_foundation_tests::canonical_splashy_spellcaster();
    crate::sorcerer_role_foundation_tests::canonical_living_lectern();
    crate::aura_packet_review_tests::embrace_tracks_type_changes_and_restores_its_creature_bonus();
    crate::mana_freeze_lock_packet_tests::sentence_scries_for_aura_controller_and_locks_attack_block_and_activation();
}

#[test]
fn attached_aura_boundaries_and_contracts_agree_through_recipients() {
    crate::prowl_packet_tests::foundation_notorious_throng_payoff_agrees_through_recipient_roots();
    crate::player_hexproof_foundation_tests::player_hexproof_lifecycle_foundations_cross_both_boundaries();
    crate::licid_foundation_tests::attachment_and_incarnation_boundaries_agree_through_serialized_player_views();
    crate::content::job_select_tests::departed_source_and_missing_keyword_survive_both_recipient_roots();
    attached_aura_packet::owner_shuffle_and_attachment_incarnations();
    attached_aura_packet::aura_retargeting_and_repeated_activations();
    attached_aura_packet::creature_grants_pay_and_use_the_recipient_controller();
    crate::attached_effect_packet_tests::assert_packet_behavior();
    crate::entry_draw_aura_packet_tests::enchant_rejects_noncreatures_and_respects_controller_not_owner();
    crate::entry_draw_aura_packet_tests::multiple_auras_stack_bonuses_and_trigger_independently();
    crate::oracle_aura_tests::assert_packet_contracts();
}

#[test]
fn general_choice_executes_a_pending_resolution_object_choice() {
    crate::charm_packet_review_tests::dromar_targetless_life_counter_and_shrink_duration();
    crate::sorcerer_role_foundation_tests::sorcery();
    crate::sorcerer_role_foundation_tests::zero_targets();
    crate::sorcerer_role_foundation_tests::creature_cast_near_miss();
    crate::cast_token_transform_packet_tests::hermit_uses_each_players_previous_turn_count_on_each_face();
    crate::prowl_packet_tests::foundation_other_controller_agrees_through_recipient_roots();
    crate::confluence_detain_packet_tests::confluence_repeats_life_and_exile_but_requires_exactly_three_modes();
    crate::confluence_detain_packet_tests::canonical_confluence_tokens_have_vigilance();

    crate::transmute_foundation_tests::paid_activation_and_library_choice_roundtrip_and_rebuild_for_both_recipients();
    crate::rebound_regeneration_packet_tests::rebound_effects_expire_and_optional_casts_are_free();
    crate::pump_scry_packet_tests::scry_activations_require_colored_generic_and_tap_costs();
    crate::splice_soulshift_packet_tests::torii_vigilance_and_optional_soulshift_are_observed_before_departure();
    crate::splice_soulshift_packet_tests::torii_soulshift_rejects_ineligible_targets();
    crate::splice_soulshift_packet_tests::torii_soulshift_accepts_noncreature_spirits_and_uses_its_controller();
    crate::spell_mastery_payment_tests::counter_payment_can_open_a_scry_group_and_rechecks_the_post_counter_graveyard();
    crate::flying_static_packet_tests::cranes_entry_counter_can_target_self_but_not_noncreatures();
    crate::flying_regeneration_packet_tests::witness_scry_can_keep_or_bottom_and_requires_full_payment();
    crate::flying_scry_packet_tests::scry_two_can_keep_split_or_bottom_and_rejects_uninspected_cards();
    crate::flying_scry_packet_tests::soulshift_limits_type_owner_zone_and_optional_return();
    crate::flying_composition_packet_tests::entry_scry_can_keep_the_card_without_drawing();
    crate::flying_composition_packet_tests::proliferate_retains_chapter_choices_through_checkpoints_and_expiration();
    super::food_life_adventure_packet_tests::every_food_creator_produces_a_food_with_the_printed_life_ability();

    crate::hybrid_card_packet_tests::cultbrand_entry_target_is_mandatory_and_accepts_any_creature();
    crate::hybrid_keyword_packet_tests::death_damage_targets_players_and_planeswalkers_but_not_lands();
    crate::reviewed_card_packet_tests::daybreak_pumps_only_its_chosen_creature_including_self_or_opponent();
    crate::reviewed_card_packet_tests::daybreak_rejects_a_noncreature_entry_target();
    crate::defender_keyword_packet_tests::surveil_costs_and_optional_keep_are_enforced();
    crate::defender_keyword_packet_tests::scry_can_keep_the_top_card_without_drawing();
    rebound::rebound_choices_resume_targets_variables_and_decline_without_early_rejection();
    crate::cycling_packet_tests::entry_counters_target_self_or_opponent_and_food_pays_costs();
    let compiler = crate::CasePackCompiler::new().unwrap();
    cycling_packet::source_prevention_requires_artifact_choice_and_expires_after_cleanup(&compiler);
    for source in [UPKEEP_SACRIFICE, PENDING_TRIGGER_TARGET] {
        let parsed = parse_input(source, "pending-choice.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack).unwrap();
        let result = execute_fixture(fixture, &input).unwrap();
        assert_eq!(result.report.category, CaseCategory::Legal);
    }
}

#[test]
fn chosen_discard_choice_is_projected_only_to_the_target_player() {
    sacrifice_discard::source_payment_precedes_private_discard_and_survives_empty_hands();
    crate::activated_corpus_review_tests::prevention_and_channel_cover_consumption_expiry_and_source_zones();
    crate::cast_token_transform_packet_tests::generic_token_and_sacrifice_foundations_have_focused_proof();
    crate::prowl_packet_tests::foundation_prevented_agrees_through_recipient_roots();
    crate::snow_hybrid_packet_review_tests::hawk_draws_before_discard_and_requires_a_ready_untapped_source();

    crate::revealed_discard_foundation_tests::hand_discard_hosts_and_chained_choices_survive_checkpoints();
    crate::landwalk_packet_tests::wraith_damage_lets_only_the_damaged_player_choose_discard();

    crate::flying_static_packet_tests::lookout_draws_before_choice_and_enforces_tap_and_mana_costs(
    );
    crate::haste_card_packet_tests::hasty_looters_discard_the_chosen_card_before_drawing();
    let parsed = parse_input(CHOSEN_DISCARD, "activated-chosen-discard.mtg").expect("parse");
    let pack = compile_fixture_pack(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let mut fixture = build_fixture(&input, pack).expect("fixture");
    let lineages = fixture
        .objects
        .iter()
        .map(|(alias, object)| {
            let lineage = fixture
                .engine
                .state()
                .objects()
                .get(*object)
                .expect("fixture object")
                .provenance
                .lineage;
            (alias.clone(), lineage)
        })
        .collect();
    let activator = fixture.players["A"];
    let target = fixture.players["B"];
    let mut driver = Driver::new(fixture.players.clone(), lineages);
    let next = next_semantic_action(&input);

    assert!(matches!(
        driver
            .execute(&mut fixture.engine, &input.actions[0], next)
            .expect("activate"),
        ActionStatus::Suspended
    ));

    let target_view = fixture.engine.project(target);
    let choice = target_view.object_choice.expect("target decision");
    let mut hand_handles = target_view
        .players
        .iter()
        .find(|player| player.id == target)
        .expect("target player")
        .hand
        .iter()
        .map(|card| card.handle)
        .collect::<Vec<_>>();
    hand_handles.sort_unstable();
    let mut candidate_handles = choice.candidates;
    candidate_handles.sort_unstable();
    assert_eq!(choice.authority, target);
    assert_eq!(choice.prompt, "Choose a card to discard");
    assert_eq!(candidate_handles, hand_handles);

    let activator_view = fixture.engine.project(activator);
    assert!(activator_view.object_choice.is_none());
    let hidden_hand = activator_view
        .players
        .iter()
        .find(|player| player.id == target)
        .expect("target player");
    assert_eq!(hidden_hand.hand_size, 2);
    assert!(hidden_hand.hand.is_empty());

    fixture.engine = vizier_magic::MagicEngine::from_serialization_record(
        fixture.engine.card_pack().clone(),
        fixture.engine.serialization_record(),
    )
    .expect("restore the targeted discard decision");
    for action in &input.actions[1..] {
        driver
            .execute(&mut fixture.engine, action, None)
            .expect("restore and answer the targeted discard decision");
    }
    assert!(fixture.engine.project(target).object_choice.is_none());
    assert_eq!(run(CHOSEN_DISCARD), CaseCategory::Legal);
}

#[test]
fn library_search_candidates_are_projected_only_to_the_searcher() {
    crate::prowl_packet_tests::earwig_targeted_search_and_shuffle_agree_through_recipient_roots();
    crate::transmute_foundation_tests::exact_value_filter_reveal_discard_and_rejection_boundaries();
    crate::entry_token_packet_tests::forestcycling_reveals_allows_no_find_and_rejects_other_land();
    crate::rebound_regeneration_packet_tests::search_and_thallid_reject_wrong_objects_and_unpaid_costs();
    crate::cycling_packet_tests::typecycling_restricts_search_and_can_fail_to_find_then_shuffle();
    crate::typecycling_packet_tests::basic_landcycling_filters_both_types_and_allows_finding_nothing();
    crate::typecycling_packet_tests::forest_and_mountaincycling_find_nonbasic_subtypes_and_reject_other_lands();
    let parsed = parse_input(LIBRARY_SEARCH, "library-search.mtg").expect("parse");
    let pack = compile_fixture_pack(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let mut fixture = build_fixture(&input, pack).expect("fixture");
    let lineages = fixture
        .objects
        .iter()
        .map(|(alias, object)| {
            let lineage = fixture
                .engine
                .state()
                .objects()
                .get(*object)
                .expect("fixture object")
                .provenance
                .lineage;
            (alias.clone(), lineage)
        })
        .collect();
    let searcher = fixture.players["A"];
    let opponent = fixture.players["B"];
    let mut driver = Driver::new(fixture.players.clone(), lineages);
    let next = next_semantic_action(&input);

    assert!(matches!(
        driver
            .execute(&mut fixture.engine, &input.actions[0], next)
            .expect("cast"),
        ActionStatus::Committed
    ));

    let searcher_view = fixture.engine.project(searcher);
    let choice = searcher_view.object_choice.expect("search decision");
    let library = searcher_view
        .zones
        .iter()
        .find(|zone| {
            zone.kind == vizier_magic::state::ZoneKind::Library && zone.owner == Some(searcher)
        })
        .expect("searcher library");
    let mut candidate_handles = choice.candidates;
    candidate_handles.sort_unstable();
    let mut library_handles = library
        .cards
        .iter()
        .map(|card| card.handle)
        .collect::<Vec<_>>();
    library_handles.sort_unstable();
    assert_eq!(choice.authority, searcher);
    assert_eq!(choice.prompt, "Choose a card from your library");
    assert_eq!(library.count, 2);
    assert_eq!(candidate_handles, library_handles);

    let opponent_view = fixture.engine.project(opponent);
    assert!(opponent_view.object_choice.is_none());
    let hidden_library = opponent_view
        .zones
        .iter()
        .find(|zone| {
            zone.kind == vizier_magic::state::ZoneKind::Library && zone.owner == Some(searcher)
        })
        .expect("hidden library");
    assert_eq!(hidden_library.count, 2);
    assert!(hidden_library.cards.is_empty());
    filtered_search::only_a_card_with_the_required_subtype_is_eligible();
    filtered_search::a_library_without_the_subtype_still_shuffles();
}

#[test]
fn hand_inspection_reveals_current_cards_only_to_the_activator() {
    crate::prowl_packet_tests::foundation_previous_turn_agrees_through_recipient_roots();
    crate::flying_scry_packet_tests::sphinx_top_access_is_private_tracks_draw_and_expires_on_departure();
    crate::flying_upkeep_packet_tests::wandering_eye_reveals_every_hand_and_new_cards_only_while_a_source_is_present();

    crate::hand_inspection_draw_tests::peek_inspects_its_target_privately_then_draws_for_its_controller();
    crate::hand_inspection_draw_tests::inspection_draw_foundation_limits_knowledge_to_the_inspected_snapshot();
    crate::hand_inspection_draw_tests::private_observations_disclose_only_the_bound_cards_to_the_viewer();
    crate::library_top_permission_tests::foundation_cases_prove_private_current_top_access_and_its_near_miss();
    let parsed = parse_input(LOOK_AT_HAND, "activated-look-at-hand.mtg").expect("parse");
    let pack = compile_fixture_pack(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let activator = fixture.players["A"];
    let target = fixture.players["B"];
    let executed = execute_fixture(fixture, &input).expect("execute");

    let activator_view = executed.fixture.engine.project(activator);
    let target_hand = activator_view
        .zones
        .iter()
        .find(|zone| zone.kind == vizier_magic::state::ZoneKind::Hand && zone.owner == Some(target))
        .expect("target hand");
    assert_eq!(target_hand.count, 3);
    assert_eq!(target_hand.cards.len(), 2);

    let target_view = executed.fixture.engine.project(target);
    assert_eq!(
        target_view
            .players
            .iter()
            .find(|player| player.id == target)
            .expect("own hand")
            .hand
            .len(),
        3
    );
    let event = executed
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .find(|event| matches!(event.kind, MagicEventKind::ObjectKnowledgeGranted { .. }))
        .expect("private knowledge event");
    assert_eq!(
        event.visibility,
        vizier_magic::state::VisibilityScope::Players(vec![activator])
    );
    let MagicEventKind::ObjectKnowledgeGranted { grants, .. } = &event.kind else {
        unreachable!()
    };
    assert_eq!(grants.len(), 2);
}

#[test]
fn additional_sacrifice_locks_the_chosen_creatures_last_known_identity() {
    crate::activated_corpus_review_tests::counter_costs_are_immediate_repeatable_and_can_kill_the_source();
    crate::aura_counter_damage_packet_tests::cost_power_uses_departed_modified_power_for_every_creature();

    crate::prowl_packet_tests::foundation_rogue_agrees_through_recipient_roots();
    crate::entry_token_packet_tests::aspirant_beholds_hand_or_permanent_or_pays_exact_tax();
    crate::entry_token_packet_tests::cohort_changeling_applies_in_hand_and_to_tokens();
    crate::flying_upkeep_packet_tests::devouring_swarm_sacrifices_as_cost_stacks_pumps_and_can_sacrifice_itself();
    crate::flying_haste_packet_tests::devastator_uses_each_announced_x_including_zero();

    crate::defender_packet_tests::variable_entry_counters_use_each_spells_x();
    crate::defender_packet_tests::sacrifice_wall_cost_accepts_self_and_rejects_wrong_subtypes_and_controllers();
    let parsed = parse_input(ADDITIONAL_SACRIFICE, "additional-sacrifice.mtg").expect("parse");
    let pack = compile_fixture_pack(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed = execute_fixture(fixture, &input).expect("execute");
    let chosen_lineage = executed.lineages["large"];
    let spell_lineage = executed.lineages["ritual"];
    let mut chosen_lki = None;
    let mut locked_choice = None;
    for batch in executed.fixture.engine.batches() {
        for event in &batch.events {
            if let MagicEventKind::ZoneChanged(changes) = &event.kind {
                for transition in &changes.transitions {
                    let lineage = transition.last_known.object.provenance.lineage;
                    if lineage == chosen_lineage {
                        chosen_lki = Some(transition.last_known.id);
                    }
                    if lineage == spell_lineage
                        && let ObjectRole::Spell(spell) = &transition.last_known.object.role
                    {
                        locked_choice = spell.choices.ordered_objects.first().cloned();
                    }
                }
            }
        }
    }
    assert_eq!(executed.report.category, CaseCategory::Legal);
    assert_eq!(locked_choice, chosen_lki.map(ObjectReference::LastKnown));
}

#[test]
fn activated_additional_sacrifice_locks_the_chosen_permanent() {
    crate::craft_activated_foundation_tests::material_threshold_and_predicate_cases_match();
    crate::aura_counter_damage_packet_tests::protected_creature_departure_keeps_its_incarnation();
    crate::death_counter_packet_tests::noncreature_triggers_filter_controller_and_type_and_pay_costs();

    crate::prowl_packet_tests::foundation_source_left_agrees_through_recipient_roots();
    crate::snow_hybrid_packet_review_tests::graveyard_token_activation_requires_sorcery_timing_and_exiles_as_cost();

    crate::confluence_detain_packet_tests::cankerbloom_requires_one_mode_payment_and_sacrifice_and_allows_empty_proliferate();
    crate::confluence_detain_packet_tests::canonical_bloom_increments_every_existing_counter_kind();

    crate::hellbent_activation_packet_tests::enforcers_sacrifices_self_and_rejects_foreign_or_wrong_costs();

    crate::shadow_shroud_packet_tests::ghoul_costs_are_paid_before_resolution_and_allow_self_sacrifice();
    crate::threshold_evasion_packet_tests::treasure_entry_and_departure_update_each_controlled_plunderer();
    crate::threshold_evasion_packet_tests::repeated_treasure_entries_update_power_and_toughness();

    crate::token_improvise_packet_tests::brood_butcher_cost_target_repeated_activation_and_expiration();

    crate::entry_token_packet_tests::captain_requires_own_soldier_and_white_mana_and_shield_expires(
    );
    crate::lifelink_card_packet_tests::sacrifice_destroy_rejects_creatures_and_cannot_repeat_payment();

    crate::flying_only_packet_tests::djinn_repetition_payment_and_controller_damage();
    crate::flying_only_packet_tests::djinn_pending_activations_survive_source_departure();
    super::food_life_adventure_packet_tests::food_life_activation_requires_two_mana_and_is_a_single_use();
    super::food_life_adventure_packet_tests::food_sacrifice_costs_refuse_nonfood_and_opponents_food(
    );
    super::food_life_adventure_packet_tests::witches_target_either_player_and_only_tempting_witch_requires_tapping();

    crate::haste_card_packet_tests::firebrand_covers_all_targets_and_cannot_reuse_sacrifice_cost();
    crate::haste_card_packet_tests::simulacrum_pays_exact_mana_and_sacrifices_for_creature_only_damage();
    crate::flying_activation_packet_tests::death_tracking_includes_later_kills_but_expires_and_payment_may_be_declined();
    crate::flying_restriction_packet_tests::eagle_cost_is_paid_before_resolution_and_requires_a_controlled_land();
    crate::flying_scry_packet_tests::squall_drifter_requires_white_untapped_ready_source_and_creature_target();
    crate::reviewed_card_packet_tests::elixir_entry_costs_and_each_life_amount_are_distinct();
    crate::reviewed_card_packet_tests::both_elixir_abilities_tap_before_sacrificing();
    crate::exert_exhaust_packet_tests::guardian_exhaust_restriction_costs_and_unrestricted_trample_targets();
    crate::typecycling_packet_tests::landcycling_requires_its_mana_and_a_source_in_hand();
    crate::defender_packet_tests::indestructible_requires_your_creature_survives_source_sacrifice_and_expires();
    crate::sacrifice_activation_packet_tests::assert_catalog_sacrifice_activation_contracts();
    let compiler = crate::CasePackCompiler::new().unwrap();
    assert_departed_source_stack_alias(&compiler);
    cycling_packet::graveyard_return_requires_own_upkeep_zone_payment_and_discard();
    channel::discarded_source_stack_alias_keeps_last_known_identity();
    let parsed = parse_input(ACTIVATED_ADDITIONAL_SACRIFICE, "atog.mtg").expect("parse");
    let pack = compiler.compile_fixture(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed = execute_fixture(fixture, &input).expect("execute");
    let chosen_lineage = executed.lineages["fodder"];
    let mut chosen_lki = None;
    let mut locked_choice = None;
    for batch in executed.fixture.engine.batches() {
        for event in &batch.events {
            if let MagicEventKind::ZoneChanged(changes) = &event.kind {
                for transition in &changes.transitions {
                    if transition.last_known.object.provenance.lineage == chosen_lineage {
                        chosen_lki = Some(transition.last_known.id);
                    }
                    if let ObjectRole::StackAbility(ability) = &transition.last_known.object.role {
                        locked_choice = ability.choices.ordered_objects.first().cloned();
                    }
                }
            }
        }
    }
    assert_eq!(executed.report.category, CaseCategory::Legal);
    assert_eq!(locked_choice, chosen_lki.map(ObjectReference::LastKnown));
}

#[test]
fn multi_card_draw_commits_one_ordered_event_per_card() {
    crate::aura_corpus_review_tests::cycling_auras_change_only_their_current_hosts();

    crate::prowl_packet_tests::latchkey_entry_and_flying_agree_through_recipient_roots();
    crate::commander_foundation_tests::colored_draws_use_the_same_recipient_selection_and_draw_proposal();
    crate::library_top_target_tests::owner_library_top_placement_revalidates_targets_and_replays();
    crate::cantrip_packet_tests::an_already_tapped_target_still_allows_the_draw();
    crate::horsemanship_ascend_packet_tests::pilfered_plans_can_target_its_caster_and_mills_before_drawing();
    let compiler = crate::CasePackCompiler::new().unwrap();
    cycling_packet::cycling_requires_hand_control_and_colored_payment(&compiler);
    crate::cycling_packet_tests::cycling_pays_exact_cost_discards_before_resolution_and_is_hand_only();
    let parsed = parse_input(DRAW, "draw.mtg").expect("parse");
    let pack = compiler.compile_fixture(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed = execute_fixture(fixture, &input).expect("execute");
    let draw_events = executed
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::CardsDrawn { cards, .. } => Some(cards),
            _ => None,
        })
        .collect::<Vec<_>>();

    assert_eq!(draw_events.len(), 3);
    assert!(draw_events.iter().all(|batch| batch.transitions.len() == 1));
}

#[test]
fn mass_destruction_is_one_batch_before_the_spell_leaves_the_stack() {
    crate::aura_event_packet_review_tests::attachment_departure_tokens_retain_lki_and_exclude_nondeath();
    crate::charm_packet_review_tests::hope_modes_target_domains_and_first_strike_duration();
    crate::prowl_packet_tests::foundation_underpayment_agrees_through_recipient_roots();
    crate::deck_copies_foundation_tests::rat_colony_compiles_casts_and_scales_on_both_recipient_paths();

    crate::hellbent_activation_packet_tests::giant_adventure_recasts_and_sacrifice_filter_rejects_creatures();

    crate::commander_foundation_tests::freyalise_all_clauses_execute_through_both_recipient_roots();
    crate::fuse_foundation_tests::assert_mass_and_target_legality();
    crate::flying_static_packet_tests::adventure_creates_treasure_and_grants_only_main_face_cast();
    super::food_life_adventure_packet_tests::adventures_exile_allow_the_creature_and_refuse_a_second_adventure();

    crate::flying_restriction_packet_tests::adventure_requires_own_graveyard_creature_and_exile_permission();
    crate::reviewed_card_packet_tests::recovery_rejects_another_players_graveyard_and_cards_in_hand(
    );
    crate::horsemanship_ascend_packet_tests::mass_damage_uses_chosen_x_and_the_correct_keyword_filter();
    super::zone_move_pair_tests::fixed_target_return_moves_simultaneously_and_keeps_a_surviving_target();
    let compiler = crate::CasePackCompiler::new().unwrap();
    let mass_damage = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/05-effects/mass-damage-all-creatures.mtg"
    ));
    let parsed = parse_input(mass_damage, "mass-damage.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(result.report.category, CaseCategory::Legal);
    assert!(result.report.replay_checked);
    let view = result.fixture.engine.project(result.fixture.players["A"]);
    assert!(view.players.iter().all(|player| player.life == 19));
    let parsed = parse_input(MASS_DESTROY, "mass-destroy.mtg").expect("parse");
    let pack = compiler.compile_fixture(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed = execute_fixture(fixture, &input).expect("execute");
    let destroyed = ["plains", "forest", "artifact_land"].map(|alias| executed.lineages[alias]);
    let spell = executed.lineages["destroy_spell"];
    let zone_events = executed
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(batch),
            _ => None,
        })
        .collect::<Vec<_>>();
    let destroyed_event = zone_events
        .iter()
        .position(|batch| {
            batch.transitions.iter().all(|transition| {
                matches!(transition.last_known.object.role, ObjectRole::Permanent(_))
            }) && destroyed.iter().all(|lineage| {
                batch
                    .transitions
                    .iter()
                    .any(|transition| transition.last_known.object.provenance.lineage == *lineage)
            })
        })
        .expect("simultaneous destruction batch");
    let spell_event = zone_events
        .iter()
        .position(|batch| {
            batch.transitions.iter().any(|transition| {
                transition.last_known.object.provenance.lineage == spell
                    && matches!(transition.last_known.object.role, ObjectRole::Spell(_))
            })
        })
        .expect("spell leaves stack");

    assert!(destroyed_event < spell_event);
}

fn assert_departed_source_stack_alias(compiler: &crate::CasePackCompiler) {
    let source = include_str!("testdata/activated-shrink-stack-source.mtg");
    let parsed = parse_input(source, "departed-source-stack-alias.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let source_incarnation = fixture.objects["large_shrink"];
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, CaseCategory::Legal);
    assert!(executed.report.replay_checked);
    let stack_ability = executed
        .fixture
        .engine
        .state()
        .objects()
        .iter()
        .find_map(|(_, object)| {
            (object.provenance.lineage == executed.lineages["shrink"]).then_some(&object.role)
        })
        .unwrap();
    let ObjectRole::StackAbility(ability) = stack_ability else {
        panic!("stack ability")
    };
    assert!(matches!(ability.source, ObjectReference::LastKnown(_)));
    assert_eq!(
        executed
            .fixture
            .engine
            .object_reference_incarnation(&ability.source),
        Some(source_incarnation)
    );
    assert_ne!(
        executed
            .fixture
            .engine
            .object_reference_incarnation(&ability.source),
        Some(executed.fixture.objects["small_shrink"])
    );
    let facts = crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap();
    assert!(facts.contains("$shrink.zone = stack;"), "{facts}");
    assert!(
        facts.contains("$large_shrink.zone = A.graveyard;"),
        "{facts}"
    );
}
#[path = "execute_cycling_packet_tests.rs"]
mod cycling_packet;

#[path = "execute_plot_choice_tests.rs"]
mod plot_choice;

#[path = "sacrifice_discard_recipient_tests.rs"]
mod sacrifice_discard;

#[test]
fn upkeep_taps_before_the_sacrifice_choice() {
    let source = include_str!(
        "../../../compliance/cases/foundation/05-effects/declined-upkeep-opponent-choice-checkpoint.mtg"
    )
    // Stop on a rejected answer after restoring the opponent prompt.
    .replace("B choose for $subject choice 0 = C;", "B choose for $subject choice 0 = B;");
    let parsed = parse_input(&source, "declined-upkeep-opponent-choice-checkpoint.mtg").unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Demonic Hordes",
        "Swamp",
        "Mountain",
        "Island",
    ])
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let fixture = build_fixture(&input, pack.clone()).unwrap();
        let source = fixture.objects["subject"];
        let land = fixture.objects["land"];
        let controller = fixture.players["B"];
        let executed = super::execute_fixture_with_path(fixture, &input, path).unwrap();
        assert_eq!(executed.report.category, CaseCategory::Illegal);
        assert_eq!(
            executed.report.diagnostic.as_deref(),
            Some("chosen target is not eligible"),
        );
        let engine = &executed.fixture.engine;
        let pending = engine.pending_target_decision().expect("opponent choice");
        assert_eq!(pending.player, controller);
        assert!(matches!(
            &engine.state().objects().get(land).unwrap().role,
            ObjectRole::Permanent(_)
        ));
        let taps = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter(|event| {
                matches!(
                    &event.kind,
                    MagicEventKind::PermanentChanged { object, before, after, tapped_by: _ }
                        if *object == source && !before.tapped && after.tapped
                )
            })
            .count();
        assert_eq!(
            taps, 1,
            "the tap must commit before either choice is answered"
        );
    }
}

// The incoming component carries the entry ability in this typed-only control.
#[test]
fn mutate_incoming_component_does_not_trigger_entry() {
    let source = br#"compliance = 3;
id = "foundation.casting.mutate_no_entry";
case = "A mutation does not enter the battlefield or cause its entry trigger";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:2", "mutate", "casting"];
covers = ["702.140"];

definitions {
  card @subject { name = "Generic Mutating Beast"; types = [creature]; subtypes = [Beast]; power = 4; toughness = 4; mana_cost = [colored green 4]; oracle_text = "Mutate {1}{G}\nWhen this creature enters, draw a card."; }
  card @host { name = "Generic Host"; types = [creature]; subtypes = [Bear]; power = 2; toughness = 3; abilities { keyword vigilance; } }
}

state {
  card @subject as $subject { owner = A; zone = hand; }
  card @host as $host { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; damage = 1; }
  card "Urza's Bauble" as $filler { owner = A; zone = library; }
  mana A = { green: 1, colorless: 1 };
}

actions {
  A cast $subject choosing { mode_group 1 = [mode 2]; target_group 1 = [$host]; };
  A choose for $subject choice 0 = 1;
}
"#;
    let check = r#"legal;
$host.zone = battlefield;
$host.damage = 1;
$host.name = "Generic Mutating Beast";
A.cards_drawn = 0;
$filler.zone = A.library;
stack.objects = [];
"#;
    let mut execute = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let result = execute(
        source,
        "mutate-incoming-entry",
        crate::ExecutionPath::Native,
    );
    let output = String::from_utf8_lossy(&result.output);
    assert_eq!(result.code, 0, "{output}");
    for expected in check.lines().filter(|line| !line.is_empty()) {
        assert!(output.contains(expected), "missing {expected}: {output}");
    }
}

#[test]
fn cipher_instant_hypothetical_agrees_through_both_recipients() {
    let source = include_bytes!("testdata/cipher-instant.mtg");
    let check = include_str!("testdata/cipher-instant.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let native = run(source, "cipher-instant", crate::ExecutionPath::Native);
    let player_view = run(source, "cipher-instant", crate::ExecutionPath::PlayerView);
    let output = String::from_utf8(native.output).unwrap();
    assert_eq!(native.code, 0, "{output}");
    assert_eq!(player_view.code, 0, "{:?}", player_view.output);
    assert_eq!(output.as_bytes(), player_view.output.as_slice());
    for fact in check.lines().filter(|line| !line.is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}: {output}"
        );
    }
}

#[test]
fn renew_label_alone_does_not_enable_graveyard_activation() {
    let source = include_bytes!("testdata/renew-label-near-miss.mtg");
    let mut execute = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = execute(source, "renew-label-near-miss", path);
        assert_eq!(result.code, 1, "{path:?}: {:?}", result.output);
    }
}

#[test]
fn channel_label_alone_does_not_enable_hand_activation() {
    let source = include_bytes!("testdata/channel-label-near-miss.mtg");
    let mut execute = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = execute(source, "channel-label-near-miss", path);
        assert_eq!(result.code, 1, "{path:?}: {:?}", result.output);
    }
}
