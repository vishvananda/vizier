//! Existing corpus expectations must agree across the two command boundaries.
use crate::ExecutionPath;
#[path = "player_view_combined_roots.rs"]
mod combined_roots;
#[path = "player_view_compliance_support.rs"]
mod support;
use support::representation_contains_definition;
use support::{compare, compare_source, compare_source_using, execute_source_with_path};
#[path = "amplify_player_view_tests.rs"]
mod amplify;
#[path = "player_view_dash_tests.rs"]
mod dash;
#[path = "player_view_devoid_regression_tests.rs"]
mod devoid_regression;
#[path = "devour_player_view_tests.rs"]
mod devour;
#[path = "player_view_filtered_resolution_tests.rs"]
mod filtered_resolution;
#[path = "gift_player_view_tests.rs"]
mod gift;
#[path = "graveyard_take_player_view_tests.rs"]
mod graveyard_take;
#[path = "player_view_imprint_tests.rs"]
mod imprint;
#[path = "learn_player_view_tests.rs"]
mod learn;
#[path = "library_tops_player_view_tests.rs"]
mod library_tops;
#[path = "literal_color_player_view_tests.rs"]
mod literal_color;
#[path = "player_view_multikicker_tests.rs"]
mod multikicker;
#[path = "public_object_selection_tests.rs"]
mod public_object_selection;
#[path = "player_view_return_spell_tests.rs"]
mod return_spell;
#[path = "snow_grant_player_view_tests.rs"]
mod snow_grant;
#[path = "source_zone_player_view_tests.rs"]
mod source_zone;

#[test]
fn multiplayer_goad_and_poison_agree_through_player_view() {
    crate::afflict_foundation_tests::manticore_must_attack_when_able_but_not_when_tapped_or_new();
    for case in ["goad-all-other-creatures", "goad-requires-attack"] {
        let relative = format!("compliance/cases/foundation/03-combat/{case}.mtg");
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let source = std::fs::read(root.join(&relative)).unwrap();
        let native = execute_source_with_path(&source, &relative, ExecutionPath::Native);
        let recipient = execute_source_with_path(&source, &relative, ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            1,
            "native illegal attack: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            native.code,
            "PlayerView illegal attack: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output);
    }
    for case in [
        "foundation/03-combat/goad-allows-other-defender",
        "foundation/03-combat/goad-allows-unable",
        "foundation/05-effects/poison-each-opponent",
        "sets/C17/disrupt-decorum",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn printed_attack_trigger_goad_agrees_for_both_recipients() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/03-combat/goad-attack-trigger.mtg"
    ));
    let source = source.replace("\"goad\",", "\"goad\", \"boundary:recipient-root-order\",");
    let attack = source.replace("B attack [] at A hold;", "B attack [$subject] at A hold;");
    let optional = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/03-combat/goad-optional-declined.mtg"
    ))
    .replace("\"goad\",", "\"goad\", \"boundary:recipient-root-order\",");
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        ("goad must attack", source.as_bytes(), "illegal;"),
        ("goaded creature attacks", attack.as_bytes(), "legal;"),
        ("optional goad declined", optional.as_bytes(), "legal;"),
    ]);
}

#[test]
fn targeted_opponent_hand_groups_agree_through_player_view() {
    crate::aura_event_packet_review_tests::private_optional_discard_admits_decline_and_refuses_lands();
    crate::prowl_packet_tests::foundation_variable_cost_agrees_through_recipient_roots();
    compare("compliance/cases/sets/ICE/mind-warp.mtg");
}

#[test]
fn filtered_resolution_targets_agree_through_player_view() {
    crate::entry_tap_stun_foundation_tests::entry_tap_stun_foundations_agree_through_both_recipient_roots();
    crate::linked_target_exile_foundation_tests::owner_land_and_creature_bounce_agree_through_both_recipients();
    crate::graft_foundation_tests::canonical_exemplars_through_both_recipients();
    crate::umbra_armor_foundation_tests::paired_foundations_and_exemplars();
    filtered_resolution::assertions();
}

#[test]
fn evaluated_opponent_discard_agrees_through_player_view() {
    crate::spectacle_foundation_tests::entry_provenance_agree_through_player_view();
    crate::meld_metalcraft_packet_tests::glee_restrictions_costs_and_activation_time_condition();
    compare("compliance/cases/sets/ICE/leshrac-s-sigil.mtg");
}

#[test]
fn player_choice_target_authority_agrees_through_player_view() {
    gift::delivery_and_decline_agree();
    crate::player_view_creature_type_tests::chosen_creature_type_near_misses_agree_through_player_view();
    compare("compliance/cases/sets/DRK/preacher.mtg");
}

#[test]
fn public_entry_counter_histories_agree_through_player_view() {
    crate::entry_tap_stun_foundation_tests::entry_tap_stun_exemplars_agree_through_both_recipient_roots();
    crate::corpus_permanent_packet_review_tests::endure_departed_sources_create_the_correct_spirit(
    );
    crate::kicked_entry_packet_review_tests::gnarlid_colony();
    crate::kicked_entry_packet_review_tests::counter_grant_filters_and_ends_on_departure();
    crate::eerie_player_view_tests::assert_foundation();
    crate::graft_foundation_tests::entry_numbers_self_exclusion_and_land_source();
    crate::graft_foundation_tests::independent_graft_instances();
    crate::bolster_suspend_packet_tests::scavenger_entry_agrees_with_recipient();
    crate::bolster_suspend_packet_tests::mage_entry_agrees_with_recipient();
    crate::bolster_suspend_packet_tests::skycaptain_death_agrees_with_recipient();
    crate::bolster_suspend_packet_tests::tactician_entry_agrees_with_recipient();
    crate::bolster_suspend_packet_tests::mastodon_entry_agrees_with_recipient();
    crate::evolve_land_count_packet_tests::evolve_compositions_agree_through_views();
    crate::menace_metalcraft_packet_tests::assert_entry_counter_contract();
    crate::monarch_foundation_tests::entry_histories();

    crate::player_view_creature_type_tests::chosen_creature_type_positive_foundations_agree_through_player_view();
    crate::evolve_tests::foundation_cases_match_through_native_and_recipient_execution();
    crate::evolve_tests::exemplars_match_through_native_and_recipient_execution();
    crate::modular_foundation_tests::entry_numbers_and_independent_instances_agree_through_player_view();
    crate::upkeep_transform_packet_tests::assigned_transform_sequences_agree_through_player_view();
    crate::entry_tapped_menace_packet_tests::bruiser_entry_and_artifact_departure_agree_through_player_view();
    crate::entry_tapped_menace_packet_tests::assigned_intrinsic_entry_replacements_agree_through_player_view();
    crate::upkeep_transform_tests::foundation_agrees_through_player_view();
    crate::upkeep_transform_tests::upkeep_history_and_pending_transform_rebuild_for_both_recipients(
    );
    compare("compliance/cases/sets/DRK/frankenstein-s-monster.mtg");
}

#[test]
fn revealed_random_hand_life_choices_agree_through_player_view() {
    crate::prowl_packet_tests::foundation_wrong_type_agrees_through_recipient_roots();
    compare("compliance/cases/sets/DRK/wand-of-ith.mtg");
}

#[test]
fn random_block_piles_agree_through_player_view() {
    crate::corpus_permanent_packet_review_tests::sandskitter_outrider_rejects_one_blocker();
    crate::meld_metalcraft_packet_tests::token_flying_and_host_menace_are_real_combat_restrictions(
    );
    crate::skulk_foundation_tests::canonical_exemplars_accept_equal_blockers_and_refuse_greater_blockers();
    crate::flying_only_packet_tests::assigned_flying_combat_agrees_through_both_boundaries();
    crate::megamorph_equipment_packet_tests::printed_combat_agrees_through_both_boundaries();
    crate::entry_tapped_menace_packet_tests::bruiser_two_blockers_agree_through_player_view();
    compare("compliance/cases/sets/2ED/camouflage.mtg");
}

#[test]
fn controlled_blocking_agrees_through_player_view() {
    crate::combat_attachment_packet_review_tests::both_howler_faces_compare_current_power_and_only_chorus_makes_tokens();
    crate::tribal_legend_packet_review_tests::raphael_sneak_attacking_scope_and_departure();
    crate::flash_cleanup_foundation_tests::spider_climb_agrees_through_both_recipients();

    crate::confluence_detain_packet_tests::justiciar_all_cardinalities_restrictions_and_expiration(
    );
    crate::confluence_detain_packet_tests::justiciar_all_cardinalities_restrictions_and_expiration_player_view();
    crate::confluence_detain_packet_tests::justiciar_rejects_own_creatures();
    crate::confluence_detain_packet_tests::skywatch_flying_detain_and_expiration();
    crate::confluence_detain_packet_tests::skywatch_flying_detain_and_expiration_player_view();
    crate::confluence_detain_packet_tests::skywatch_detain_restrictions();
    crate::confluence_detain_packet_tests::skyknight_detains_noncreatures_and_rejects_lands();
    crate::confluence_detain_packet_tests::skyknight_detains_noncreatures_and_rejects_lands_player_view();
    crate::confluence_detain_packet_tests::skyknight_detain_restrictions();
    crate::confluence_detain_packet_tests::skyknight_noncreature_activation_and_land_restrictions();
    crate::confluence_detain_packet_tests::spirit_unblockability_detain_and_expiration();
    crate::confluence_detain_packet_tests::spirit_unblockability_detain_and_expiration_player_view(
    );
    crate::confluence_detain_packet_tests::spirit_detain_restrictions();
    crate::confluence_detain_packet_tests::justiciar_detain_restrictions();

    crate::spectacle_foundation_tests::life_loss_sources_agree_through_player_view();
    crate::freerunning_foundation_tests::foundation_cases_agree_through_player_view();
    crate::meld_metalcraft_packet_tests::metalcraft_counts_controller_and_updates_on_departure();
    crate::skulk_foundation_tests::foundation_power_boundaries_agree_through_both_recipients();
    crate::evolve_land_count_packet_tests::evolved_creatures_reject_only_the_forbidden_combat_action();
    crate::menace_metalcraft_packet_tests::assert_menace_contract();
    crate::flying_only_packet_tests::assigned_flyers_allow_reach_blockers();
    crate::megamorph_equipment_packet_tests::nemesis_defender_and_sunstriker_flying_restrict_combat(
    );
    crate::megamorph_equipment_packet_tests::flying_equipment_rejects_ground_blockers_through_both_boundaries();
    crate::entry_tapped_menace_packet_tests::generic_artifact_condition_rejection_agrees_through_player_view();
    crate::entry_tapped_menace_packet_tests::bruiser_single_blocker_rejection_agrees_through_player_view();
    compare("compliance/cases/sets/ICE/melee.mtg");
}

#[test]
fn public_coordinated_groups_agree_through_player_view() {
    amplify::amplify_cases_match_native_and_recipient_paths();
    devour::compare_devour_cases();
    let relative = "compliance/cases/sets/FEM/raiding-party.mtg";
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read_to_string(root.join(relative)).expect("case source");
    compare_source(relative, source.as_bytes());
    let forged = source.replace(
        "A choose for $party choice 0 = [$white];",
        "A choose for $party choice 0 = [$white_b];",
    );
    assert_ne!(forged, source);
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute_source_with_path(forged.as_bytes(), relative, path);
        assert_eq!(
            result.code,
            1,
            "{path:?} must reject an answer outside the pending choice: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
}

#[test]
fn noted_mana_occurrences_agree_through_player_view() {
    crate::hybrid_activation_packet_review_tests::locket_mana_and_sacrifice_agree_for_both_recipients();
    crate::embalm_color_packet_tests::coldsteel_hearts_record_independent_colors_through_player_view();
    crate::evolve_land_count_packet_tests::counter_mana_zero_exhaustion_and_tap_cost();
    compare("compliance/cases/sets/ICE/jeweled-amulet.mtg");
}

#[test]
fn draw_request_continuations_agree_through_player_view() {
    for case in ["venture-activation", "venture-damage", "venture-entry"] {
        compare(&format!(
            "compliance/cases/foundation/05-effects/{case}.mtg"
        ));
    }
    for case in [
        "foundation/05-effects/draw-reveal-discard-obeys-discard-replacement",
        "foundation/05-effects/library-selection-draw-replacement",
        "sets/ARN/aladdins-lamp",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn public_draw_denial_declines_agree_through_player_view() {
    crate::aura_granted_control_packet_tests::cases_agree("opponent-");
    crate::prowl_packet_tests::foundation_zero_cost_agrees_through_recipient_roots();
    compare(
        "compliance/cases/foundation/07-turn/revealed-draw-denial-passes-to-each-other-player.mtg",
    );
}

#[test]
fn cleanup_before_constrained_untap_agrees_through_player_view() {
    crate::mana_freeze_lock_packet_tests::rush_expires_after_exactly_one_controller_untap();

    crate::meld_metalcraft_packet_tests::entry_grants_exclude_source_opponent_and_late_entries_and_expire();
    crate::morph_card_packet_tests::subtype_pumps_accept_either_controller_stack_and_expire_at_cleanup();
    compare("compliance/cases/foundation/07-turn/cleanup-discard-then-untap-maximum-choice.mtg");
    crate::improvise_entry_card_packet_tests::cleanup_before_constrained_untap_agrees_through_player_view();
}

#[test]
fn exile_permissions_agree_through_player_view() {
    crate::linked_target_exile_foundation_tests::artifact_and_unrelated_exile_agree_through_both_recipients();
    crate::spectacle_foundation_tests::costs_agree_through_player_view();
    crate::evolve_land_count_packet_tests::land_count_and_adventure_sequences_agree_through_views();
    imprint::linked_exiler_origins_agree();
    for case in ["elkin-bottle", "ice-cauldron"] {
        compare(&format!("compliance/cases/sets/ICE/{case}.mtg"));
    }
}

#[test]
fn scheduled_choices_agree_through_player_view() {
    crate::linked_target_exile_foundation_tests::separate_trigger_timing_agrees_through_both_recipients();
    let mut failures = Vec::new();
    for case in ["barbarian-guides", "mountain-titan", "necropotence"] {
        let relative = format!("compliance/cases/sets/ICE/{case}.mtg");
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let source = std::fs::read(root.join(&relative)).expect("case source");
        let native = execute_source_with_path(&source, &relative, ExecutionPath::Native);
        let recipient = execute_source_with_path(&source, &relative, ExecutionPath::PlayerView);
        if native.code != 0 || recipient.code != 0 || native.output != recipient.output {
            failures.push(format!(
                "{relative}: native={} {}; PlayerView={} {}",
                native.code,
                String::from_utf8_lossy(&native.output),
                recipient.code,
                String::from_utf8_lossy(&recipient.output)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn attack_land_sacrifices_agree_through_player_view() {
    crate::morph_card_packet_tests::serpent_requires_defenders_island_and_ignores_its_printed_rules_face_down();
    for case in [
        "foundation/03-combat/attack-cost-sacrifices-chosen-lands",
        "sets/ICE/flooded-woodlands",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn state_based_legend_choices_agree_through_player_view() {
    crate::tribal_legend_packet_review_tests::colossus_turn_controller_other_and_departure();
    for case in [
        "legend-rule-duplicate-names",
        "legend-rule-copy-choice",
        "legend-rule-simultaneous-groups",
    ] {
        compare(&format!(
            "compliance/cases/foundation/05-effects/{case}.mtg"
        ));
    }
}

#[test]
fn resolution_mana_payments_agree_through_player_view() {
    crate::aura_corpus_review_tests::declining_second_upkeep_restores_the_original_controller();

    crate::evolve_land_count_packet_tests::ward_own_spell_and_exact_payment();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut failures = Vec::new();
    let cases = [
        "ALL/inheritance",
        "ATQ/urzas-miter",
        "FEM/thrull-wizard",
        "FEM/vodalian-mage",
        "ICE/forgotten-lore",
        "ICE/freyalise-s-charm",
        "ICE/hematite-talisman",
        "ICE/lapis-lazuli-talisman",
        "ICE/malachite-talisman",
        "ICE/nacre-talisman",
        "ICE/onyx-talisman",
    ]
    .map(|case| {
        let relative = format!("compliance/cases/sets/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("case source");
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        let native = execute(&source, &relative, ExecutionPath::Native);
        let recipient = execute(&source, &relative, ExecutionPath::PlayerView);
        if native.code != 0 || recipient.code != 0 || native.output != recipient.output {
            failures.push(format!(
                "{relative}: native={} {}; PlayerView={} {}",
                native.code,
                String::from_utf8_lossy(&native.output),
                recipient.code,
                String::from_utf8_lossy(&recipient.output),
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn evaluated_library_inspections_agree_through_player_view() {
    crate::kinship_player_view_tests::kinship_foundation_agrees_through_recipient_roots();
    explore_templates::generated_cases_agree_through_both_recipients();
    for case in [
        "foundation/05-effects/explore-nonland-on-top",
        "foundation/05-effects/explore-nonland-to-graveyard",
        "sets/5DN/serum-visions",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn recorded_public_sacrifice_costs_agree_through_player_view() {
    crate::aura_granted_control_packet_tests::cases_agree("ransom-");
    for case in [
        "sets/ICE/drought",
        "sets/LEG/sword-of-the-ages",
        "foundation/flow67/scry-after-a-paid-sacrifice",
        "foundation/flow67/surveil-after-a-paid-sacrifice",
        "sets/FIN/namazu-trader-declines",
        "sets/RNA/undercity-scavenger-left",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn unpayable_payments_are_rejected_through_player_view() {
    crate::aura_corpus_review_tests::repeated_upkeep_requires_mana_for_every_age_counter();

    crate::spectacle_foundation_tests::near_misses_agree_through_player_view();
    crate::fuse_foundation_tests::assert_cast_boundaries();
    crate::escape_foundation_tests::escape_rejections_agree_through_player_view(
        &mut execute_source_with_path,
    );
    for case in [
        "foundation/04-mana/additional-sacrifice-cannot-sacrifice-source-twice",
        "foundation/04-mana/target-count-cost-rejects-underpayment",
    ] {
        compare_rejection(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn targeted_cost_discounts_agree_through_player_view() {
    crate::megamorph_equipment_packet_tests::equip_requires_its_cost_own_creature_and_sorcery_timing();
    for case in [
        "foundation/04-mana/equip-target-cost-reduction",
        "sets/HOB/dwarven-mauler",
        "sets/FUT/spellwild-ouphe",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
    for case in [
        "foundation/04-mana/equip-target-cost-reduction-other-target",
        "foundation/04-mana/equip-target-cost-reduction-non-equip",
    ] {
        compare_rejection(&format!("compliance/cases/{case}.mtg"));
    }
}

fn compare_rejection(relative: &str) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read(root.join(relative)).expect("case source");
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute_source_with_path(&source, relative, path);
        assert_eq!(
            result.code,
            1,
            "{path:?} must reject {relative}: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
}

#[test]
fn bounded_payment_comparison_does_not_reject_a_legal_spell() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let relative = "compliance/cases/sets/VIS/infernal-harvest.mtg";
    let source = std::fs::read(root.join(relative)).expect("case source");
    let native = execute_source_with_path(&source, relative, ExecutionPath::Native);
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    let recipient = execute_source_with_path(&source, relative, ExecutionPath::PlayerView);
    match recipient.code {
        0 => assert_eq!(recipient.output, native.output),
        3 => assert!(
            String::from_utf8_lossy(&recipient.output).contains("truncated=true"),
            "bounded payment must report its incomplete comparison: {}",
            String::from_utf8_lossy(&recipient.output)
        ),
        code => panic!(
            "legal payment cannot be classified as illegal or faulted ({code}): {}",
            String::from_utf8_lossy(&recipient.output)
        ),
    }
}

#[test]
fn registered_cleanup_agrees_through_player_view() {
    crate::corpus_permanent_packet_review_tests::merciless_eternal_pays_each_time_and_afflicts_once_per_blocking_event();
    crate::afflict_foundation_tests::exemplar_prowess_and_activated_pump_expire_at_end_of_turn();
    crate::kicked_entry_packet_review_tests::repeated_pump_expires();
    crate::meld_metalcraft_packet_tests::mishra_team_keywords_and_opponent_debuff_expire();
    for case in [
        "foundation/07-turn/marked-land-cleanup-each-upkeep",
        "sets/2ED/cyclopean-tomb-cleans-marked-land",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn registered_unblocked_observers_agree_through_player_view() {
    crate::afflict_foundation_tests::afflict_foundations_and_exemplars_agree_through_player_view();
    crate::monarch_enchantment_tests::attacked_controller_defenders_agree_through_player_view();
    crate::kicked_entry_packet_review_tests::aether_figment();
    for case in [
        "sets/FEM/delif-s-cone",
        "sets/FEM/delif-s-cube",
        "sets/ICE/gaze-of-pain",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn registered_reference_schedules_agree_through_player_view() {
    crate::afflict_foundation_tests::roots::afflict_defender_and_departed_source_rebuild_for_both_recipients();
    crate::monarch_enchantment_tests::entry_and_attack_captures_roundtrip_and_resolve_from_both_recipient_roots();
    crate::monarch_root_tests::monarch_spell_entry_trigger_and_inherent_draw_roundtrip_to_independent_roots();
    for case in [
        "sets/FEM/rainbow-vale",
        "sets/ICE/gravebind",
        "sets/ICE/panic",
        "sets/ICE/battle-cry",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn registered_native_step_actions_agree_through_player_view() {
    crate::kicked_entry_packet_review_tests::vodalian_serpent();
    for case in [
        "sets/ICE/sacred-boon",
        "sets/ICE/winter-s-chill",
        "sets/LEG/infinite-authority",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn evaluated_chosen_discard_agrees_through_player_view() {
    for case in [
        "foundation/05-effects/activated-chosen-discard",
        "sets/2ED/disrupting-scepter",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
    // This fixture ends with an illegal activation on the opponent's turn.
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let relative = "compliance/cases/sets/CON/scepter-of-fugue.mtg";
    let source = std::fs::read_to_string(root.join(relative)).expect("case source");
    let illegal = "  B activate $other_scepter ability printed 1 targeting A;\n";
    assert_eq!(source.matches(illegal).count(), 1);
    // Prove the preceding activation and discard succeed before checking the
    // illegal command. The recipient offer rejects it before native payment,
    // so the two boundaries own different diagnostic messages.
    compare_source(relative, source.replace(illegal, "").as_bytes());
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute_source_with_path(source.as_bytes(), relative, path);
        assert_eq!(
            result.code,
            1,
            "{path:?} must reject activation on the opponent's turn: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
}

#[test]
fn evaluated_hand_to_library_choices_agree_through_player_view() {
    crate::equipment_packet_review_tests::granted_scry_moves_and_allows_both_choices();
    let cases = [
        "sets/ICE/brainstorm",
        "sets/MH3/brainsurge",
        "sets/FEM/conch-horn",
    ];
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = cases.map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("canonical hand-to-library case");
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
}

#[test]
fn evaluated_draw_discard_batches_agree_through_player_view() {
    let cases = [
        "foundation/05-effects/draw-then-discard-chosen",
        "sets/ARN/bazaar-of-baghdad",
        "sets/10E/merfolk-looter",
        "sets/ATQ/jalum-tome",
    ];
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = cases.map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("canonical draw and discard case");
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
}

#[test]
fn linked_combat_and_step_observers_agree_through_player_view() {
    crate::outlast_enlist_packet_review_tests::enlist_and_sacrifice_require_eligible_objects_and_payment();
    crate::enlist_foundation_tests::assert_paired_foundations();
    crate::monarch_enchantment_tests::marchesas_decree_agrees_through_player_view();
    crate::battalion_foundation_tests::assert_paired_foundations(&mut execute_source_with_path);
    crate::monarch_foundation_tests::damage_transfer();

    for case in [
        "foundation/03-combat/goblin-flotilla",
        "foundation/03-combat/sole-blocker-history-survives-departure",
        "sets/FEM/goblin-flotilla",
        "sets/ARN/mijae-djinn",
        "sets/ARN/ydwen-efreet-win",
        "sets/ARN/ydwen-efreet-loss",
        "sets/ARN/ydwen-efreet-departed",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn linked_public_damage_history_observers_agree_through_player_view() {
    crate::skulk_foundation_tests::retained_and_public_damage_histories_agree();
    crate::monarch_enchantment_tests::attacked_controller_lifetimes_agree_through_player_view();
    crate::celebration_foundation_tests::foundations_agree_through_player_view();
}

#[test]
fn linked_schedule_producers_agree_through_player_view() {
    crate::flash_cleanup_foundation_tests::parapet_agrees_through_both_recipients();

    crate::monarch_foundation_tests::repeated_acquisition();
    crate::blitz_foundation_tests::exemplars_agree_through_both_recipients();
    crate::improvise_entry_card_packet_tests::linked_schedule_producers_agree_through_player_view();
}

#[test]
fn linked_object_watchers_agree_through_player_view() {
    crate::aura_granted_control_packet_tests::cases_agree("return-");
    crate::monarch_foundation_tests::source_entries();

    for case in [
        "foundation/05-effects/grant-islandwalk-and-destroy-source-when-target-dies",
        "sets/ARN/sandals-of-abdallah",
        "sets/DRK/runesword",
        "sets/DRK/war-barge",
        "sets/DRK/whippoorwill",
        "sets/ICE/kjeldoran-elite-guard",
        "sets/ICE/kjeldoran-guard",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn linked_source_and_controller_watchers_agree_through_player_view() {
    crate::blitz_foundation_tests::haste_and_incarnation_and_permission_near_misses_agree_through_both_recipients();
    crate::menace_metalcraft_packet_tests::assert_metalcraft_contract();
    crate::entry_tapped_menace_packet_tests::generic_artifact_condition_departure_agrees_through_player_view();
    for case in [
        "foundation/05-effects/source-untap-destroys-controlled-target",
        "sets/ICE/merieke-ri-berit",
        "sets/ICE/phantasmal-mount",
        "sets/ICE/magus-of-the-unseen",
        "sets/ICE/ray-of-command",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn attached_and_tapped_trigger_subjects_agree_through_player_view() {
    crate::aura_granted_control_packet_tests::cases_agree("control-");
    crate::aura_event_packet_review_tests::damage_trigger_retains_the_observed_incarnation_after_departure();
    crate::activated_aura_packet_review_tests::cards_and_foundations_agree_through_player_view();
    crate::activated_aura_packet_review_tests::copy_readiness_and_count_pump_timing_agree_through_player_view(
    );
    crate::activated_aura_packet_review_tests::roots::copy_count_named_token_and_source_return_rebuild_for_each_recipient();
    for case in [
        "sets/FEM/farrel-s-mantle",
        "sets/ICE/cloak-of-confusion",
        "sets/ICE/freyalise-s-winds",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn scheduled_constants_and_blocking_queries_agree_through_player_view() {
    for case in [
        "sets/ALL/fevered-strength",
        "sets/ICE/formation",
        "sets/ICE/lightning-blow",
        "sets/ICE/touch-of-vitae",
        "sets/ICE/updraft",
        "sets/FEM/vodalian-war-machine",
        "sets/ICE/walking-wall",
        "sets/LEG/wall-of-wonder",
        "sets/LEG/kry-shield",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
    let relative = "compliance/cases/sets/DRK/tower-of-coireall.mtg";
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read(root.join(relative)).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute_source_with_path(&source, relative, path);
        assert_eq!(
            result.code,
            1,
            "{path:?} must reject the Wall blocker: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
}

#[test]
fn printed_intrinsic_costs_agree_through_player_view() {
    crate::blitz_foundation_tests::cost_variants_and_death_draw_agree_through_both_recipients();
    for case in [
        "foundation/04-mana/affinity-artifacts",
        "foundation/04-mana/affinity-forests",
        "foundation/04-mana/affinity-swamps",
        "foundation/04-mana/target-count-cost-increase",
        "sets/MRD/frogmite",
        "sets/MRD/myr-enforcer",
        "sets/DST/dross-golem",
        "sets/DST/tangle-golem",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn committed_crew_selections_agree_through_player_view() {
    for case in [
        "foundation/05-effects/crew-single-power",
        "foundation/05-effects/crew-combined-power",
        "sets/AER/consulate-dreadnought",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn crew_rejects_insufficient_power_through_both_boundaries() {
    let relative = "compliance/cases/foundation/05-effects/crew-rejects-insufficient-power.mtg";
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read(root.join(relative)).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute_source_with_path(&source, relative, path);
        assert_eq!(
            result.code,
            1,
            "{path:?}: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
}

#[test]
fn phyrexian_source_and_life_payments_agree_through_player_view() {
    crate::morph_phyrexian_packet_tests::dragon_payment_amounts_and_stacked_self_pumps_are_observable();
    crate::player_view_phyrexian_payment_tests::phyrexian_payment_roots_preserve_both_recipients_and_selected_life();
    let relative = "compliance/cases/sets/NPH/porcelain-legionnaire.mtg";
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read_to_string(root.join(relative)).unwrap();
    let before = "mana A = { colorless: 2 };";
    assert!(source.contains(before));
    let source = source.replace(
        before,
        r#"mana A = { colorless: 0 };
  card "Forest" as $cost_source_one { owner = A; controller = A; zone = battlefield; }
  card "Forest" as $cost_source_two { owner = A; controller = A; zone = battlefield; }"#,
    );
    compare_source(relative, source.as_bytes());
}

#[test]
fn morph_casts_and_reveals_agree_through_player_view() {
    crate::morph_card_packet_tests::every_card_masks_and_restores_characteristics_for_its_exact_morph_cost();
    crate::haste_hexproof_packet_tests::canonical_morph_and_forest_cases_run_through_both_recipients();

    crate::morph_phyrexian_packet_tests::mawcor_masks_abilities_and_restores_flying_when_turned_up(
    );
    crate::megamorph_equipment_packet_tests::megamorph_masks_keywords_and_restores_them_with_one_counter();
    for case in [
        "morph_face_down",
        "morph_blue_turn_up",
        "morph_black_turn_up",
        "morph_green_turn_up",
        "morph_generic_turn_up",
    ] {
        compare(&format!(
            "compliance/cases/foundation/02-casting/{case}.mtg"
        ));
    }
}

#[test]
fn captured_target_power_schedules_agree_through_player_view() {
    for case in [
        "03-combat/berserk-allows-upkeep-cast",
        "03-combat/berserk-doubles-power-and-tramples",
        "05-effects/berserk-negative-power-adds-zero",
        "05-effects/berserk-nonattacker-survives",
        "05-effects/berserk-delayed-destroy-allows-regeneration",
    ] {
        compare(&format!("compliance/cases/foundation/{case}.mtg"));
    }
}

#[test]
fn stored_landwalk_and_mana_replacements_agree_through_player_view() {
    crate::tribal_legend_packet_review_tests::eladamri_global_shroud_forestwalk_and_self_exclusion(
    );
    for case in ["illusionary-presence", "naked-singularity", "reality-twist"] {
        compare(&format!("compliance/cases/sets/ICE/{case}.mtg"));
    }
}

#[test]
fn explicit_named_card_choices_agree_through_player_view() {
    for case in ["demonic-consultation", "vexing-arcanix"] {
        compare(&format!("compliance/cases/sets/ICE/{case}.mtg"));
    }
}

#[test]
fn optional_object_cancellation_agrees_through_player_view() {
    crate::graft_foundation_tests::optional_movement_and_near_misses();
    crate::bolster_suspend_packet_tests::suspend_declines_agree_with_recipient();
    crate::modular_foundation_tests::death_last_known_choice_and_near_misses_agree_through_player_view();
    compare("compliance/cases/foundation/05-effects/staged-sacrifice-search-optional-empty.mtg");
    for case in ["FEM/tourach-s-chant", "HML/didgeridoo", "ICE/altar-of-bone"] {
        compare(&format!("compliance/cases/sets/{case}.mtg"));
    }
}

#[test]
fn manual_mana_choices_agree_through_player_view() {
    crate::mana_freeze_lock_packet_tests::mana_is_exact_and_creature_activations_pay_tap_and_sickness();

    crate::player_view_chosen_color_mana_tests::assert_manual_mana_contract();
    for case in [
        "2X2/phyrexian-altar",
        "DRK/standing-stones",
        "FUT/utopia-mycon",
        "LGN/blood-celebrant",
        "VIS/diamond-kaleidoscope",
    ] {
        compare(&format!("compliance/cases/sets/{case}.mtg"));
    }
}

#[test]
fn phyrexian_casts_preserve_selected_mana_and_life_through_player_view() {
    crate::morph_phyrexian_packet_tests::dragon_combat_and_cleanup_agree_through_player_view();
    crate::player_view_phyrexian_payment_tests::phyrexian_activations_and_exemplars_agree_through_player_view();
    for color in ["white", "blue", "black", "red", "green"] {
        for payment in ["mana", "life"] {
            compare(&format!(
                "compliance/cases/foundation/04-mana/phyrexian-{color}-{payment}.mtg"
            ));
        }
    }
    compare("compliance/cases/foundation/04-mana/phyrexian-double-green-mixed.mtg");
    for card in [
        "porcelain-legionnaire",
        "slash-panther",
        "spined-thopter",
        "thundering-tanadon",
    ] {
        compare(&format!("compliance/cases/sets/NPH/{card}.mtg"));
    }
}

#[test]
fn tapped_mana_sources_keep_their_non_tapping_activations_through_player_view() {
    crate::morph_card_packet_tests::cavern_regains_mana_ability_without_creature_tap_restrictions();
    for part in ["eye", "heart", "horn", "skull", "tooth"] {
        compare(&format!("compliance/cases/sets/MMQ/{part}-of-ramos.mtg"));
    }
}

#[test]
fn phyrexian_casts_reject_unaffordable_life_through_both_boundaries() {
    crate::morph_phyrexian_packet_tests::dragon_life_payments_do_not_replace_generic_mana_or_unaffordable_life();
    crate::player_view_phyrexian_payment_tests::ordinary_symbols_and_unaffordable_life_are_refused_by_both_boundaries();
    let relative = "compliance/cases/foundation/04-mana/phyrexian-black-life.mtg";
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read_to_string(root.join(relative)).unwrap();
    assert!(source.contains("life = 20;"));
    let source = source.replace("life = 20;", "life = 1;");
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute_source_with_path(source.as_bytes(), relative, path);
        assert_eq!(
            result.code,
            1,
            "{path:?}: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
}

#[test]
fn observed_special_actions_agree_through_player_view() {
    crate::morph_card_packet_tests::turn_up_is_a_special_action_during_combat_and_pump_abilities_are_masked();
    for case in [
        "05-effects/repeatable-paid-prevention-special-action",
        "07-turn/delayed-life-loss-independent-payment",
    ] {
        compare(&format!("compliance/cases/foundation/{case}.mtg"));
    }
    for case in ["2ED/guardian-angel-repeats-paid-prevention", "FEM/heroism"] {
        compare(&format!("compliance/cases/sets/{case}.mtg"));
    }
}

#[test]
fn optional_damage_decline_remains_distinct_through_player_view() {
    crate::morph_card_packet_tests::tap_activations_refuse_bad_targets_costs_and_summoning_sickness(
    );
    crate::morph_phyrexian_packet_tests::mawcor_tap_cost_and_any_target_domain_are_exact();
    compare("compliance/cases/sets/DRK/blood-of-the-martyr.mtg");
}

#[test]
fn hybrid_costs_agree_through_player_view_compliance() {
    crate::meld_metalcraft_packet_tests::retrace_repeats_pays_real_mana_and_requires_own_land();
    compare("compliance/cases/foundation/04-mana/colored-hybrid-either-color.mtg");
}

#[test]
fn unprinted_threshold_artifact_boundary_remains_private() {
    const SOURCE: &str = include_str!("testdata/conditional-enters-tapped-boundary-artifact.mtg");
    const CHECK: &str = include_str!("testdata/conditional-enters-tapped-boundary-artifact.check");
    // The printed land cases discriminate the condition above and below 13.
    // This synthetic artifact keeps only the original fixture's assertion.
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute_source_with_path(SOURCE.as_bytes(), "artifact at 13 life", path);
        let output = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, 0, "{path:?}: {output}");
        for assertion in CHECK.lines() {
            assert!(
                output.lines().any(|line| line == assertion),
                "{path:?} missing {assertion}: {output}"
            );
        }
    }
}

#[test]
fn convoke_and_delve_cannot_pay_colorless_symbols_through_either_boundary() {
    for (name, source, check) in [
        (
            "convoke-cannot-pay-colorless-symbol",
            include_bytes!("testdata/convoke-cannot-pay-colorless-symbol-original.mtg").as_slice(),
            include_str!("testdata/convoke-cannot-pay-colorless-symbol-original.check"),
        ),
        (
            "delve-colorless-refused",
            include_bytes!("testdata/delve-colorless-refused-original.mtg").as_slice(),
            include_str!("testdata/delve-colorless-refused-original.check"),
        ),
    ] {
        assert_eq!(check, "illegal;\n");
        let generic = std::str::from_utf8(source).unwrap().replacen(
            "mana_cost = [colorless 1]",
            "mana_cost = [generic 1]",
            1,
        );
        assert_ne!(generic.as_bytes(), source, "{name}");
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_source_with_path(source, name, path);
            assert_eq!(
                result.code,
                1,
                "{name} {path:?}: {}",
                String::from_utf8_lossy(&result.output)
            );
            let payable = execute_source_with_path(generic.as_bytes(), name, path);
            assert_eq!(
                payable.code,
                0,
                "{name} {path:?} with a generic cost: {}",
                String::from_utf8_lossy(&payable.output)
            );
        }
    }
}

#[test]
fn convoke_agrees_through_player_view_compliance() {
    crate::kicked_entry_packet_review_tests::kavu_primarch();
    compare("compliance/cases/foundation/04-mana/convoke-casts-with-creature.mtg");
}

#[test]
fn kicker_agrees_through_player_view_compliance() {
    crate::kicked_entry_packet_review_tests::baloth_gorger();
    crate::kicked_entry_packet_review_tests::ghastly_gloomhunter();
    multikicker::payment_counts_agree(compare, execute_source_with_path);
    compare("compliance/cases/foundation/02-casting/kicker-spell-draw.mtg");
}

#[test]
fn treasure_activation_agrees_through_player_view_compliance() {
    compare("compliance/cases/foundation/05-effects/treasure-created-and-spent.mtg");
    for case in [
        "MSH/stark-industries-executive",
        "OTJ/treasure-dredger",
        "SNC/glittermonger",
    ] {
        compare(&format!("compliance/cases/sets/{case}.mtg"));
    }
}

#[test]
fn mana_converters_agree_through_player_view_compliance() {
    for case in [
        "ALL/agent-of-stromgald",
        "APC/ceta-disciple",
        "CHK/orochi-leafcaller",
    ] {
        compare(&format!("compliance/cases/sets/{case}.mtg"));
    }
}

#[test]
fn modal_trigger_from_payment_agrees_through_player_view_compliance() {
    compare(
        "compliance/cases/foundation/06-stack/modal-trigger-from-a-paid-cost-keeps-its-choice.mtg",
    );
}

#[test]
fn public_object_costs_agree_through_player_view_compliance() {
    for case in [
        "foundation/02-casting/soul-exchange",
        "foundation/04-mana/additional-sacrifice-and-mana-source-sacrifice",
        "foundation/04-mana/additional-sacrifice-divides-mana-value",
        "sets/ATQ/atog",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}

#[test]
fn illegal_casts_land_limits_and_targets_are_rejected_through_player_view() {
    crate::tribal_legend_packet_review_tests::dinosaur_hexproof_targets_and_trample_assignment();
    crate::kicked_entry_packet_review_tests::evasion_hexproof_and_island_restrictions_reject_the_exact_illegal_action();
    crate::hybrid_card_packet_tests::minister_hybrid_cost_tap_payment_and_creature_domain();
    crate::hybrid_card_packet_tests::hybrid_restrictions_reject_through_recipient_payment_and_action_handles();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    for case in [
        "02-casting/cannot-cast-land",
        "02-casting/cannot-cast-land-creature",
        "02-casting/ordinary-land-play-limit",
        "02-casting/flash-near-miss",
        "06-stack/target-change-rejects-the-current-target",
        "05-effects/choose-one-or-both-rejects-wrong-target",
        "03-combat/defender-rejects-attacker",
        "03-combat/landwalk-rejects-matching-land-blocker",
    ] {
        let relative = format!("compliance/cases/foundation/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).unwrap();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_source_with_path(&source, &relative, path);
            assert_eq!(
                result.code,
                1,
                "{path:?} {relative}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
    }
}

#[test]
fn explicit_bands_agree_through_the_player_view_manual_command_owner() {
    compare("compliance/cases/foundation/03-combat/banding-bands-with-nonbander.mtg");
    compare("compliance/cases/foundation/03-combat/banding-propagates-and-assigns.mtg");
}

#[test]
fn concession_during_an_opponents_choice_agrees_through_player_view() {
    compare("compliance/cases/foundation/01-life/concede-during-target-choice.mtg");
}

#[test]
fn source_owner_activation_agrees_through_player_view() {
    crate::hybrid_card_packet_tests::nectars_x_zero_and_nonzero_pay_exactly_and_require_tap();
    compare("compliance/cases/sets/2ED/personal-incarnation.mtg");
}

#[test]
fn flashback_casts_agree_through_player_view() {
    crate::convert_foundation_tests::convert_faces_and_near_miss_agree_through_player_view();
    crate::converted_cast_foundation_tests::converted_cast_faces_costs_and_refusals_agree_through_player_view();
    crate::flashback_packet_tests::assigned_cases_agree_through_player_view();
    crate::disturb_foundation_tests::disturb_casting_and_replacements_agree_through_player_view();
    crate::disturb_foundation_tests::disturb_aura_agrees_through_player_view();
    crate::disturb_foundation_tests::disturb_rejections_agree_through_player_view();
    dash::dash_casts_agree_through_player_view();
    for slug in [
        "colored-cost",
        "generic-cost",
        "graveyard-life-cost",
        "hand-life-cost",
        "later-turn-recast",
        "normal-cast-near-miss",
        "reentered-near-miss",
    ] {
        compare(&format!(
            "compliance/cases/foundation/02-casting/warp-{slug}.mtg"
        ));
    }
    for slug in ["same-turn-rejected", "graveyard-near-miss"] {
        let relative = format!("compliance/cases/foundation/02-casting/warp-{slug}.mtg");
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let source = std::fs::read(root.join(&relative)).unwrap();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_source_with_path(&source, &relative, path);
            assert_eq!(
                result.code,
                1,
                "{relative}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
    }
    for case in [
        "EOE/bygone-colossus",
        "EOE/germinating-wurm",
        "EOE/red-tiger-mechan",
        "EOE/timeline-culler",
        "THB/glimpse-of-freedom",
        "THB/fruit-of-tizerus",
        "THB/sweet-oblivion",
        "M3C/bloodbraid-challenger",
    ] {
        compare(&format!("compliance/cases/sets/{case}.mtg"));
    }
    crate::escape_foundation_tests::escape_cases_agree_through_serialized_player_views_and_independent_roots(&mut execute_source_with_path);
    compare("compliance/cases/foundation/02-casting/flashback-single-mana.mtg");
    compare("compliance/cases/foundation/02-casting/flashback-countered.mtg");
    compare("compliance/cases/foundation/02-casting/flashback-multiple-symbols.mtg");
}

#[test]
fn adventure_exile_permission_agrees_through_player_view() {
    crate::improvise_morbid_packet_tests::recipient_card_contracts();
    crate::menace_metalcraft_packet_tests::assert_adventure_contract();
    crate::flying_activation_card_packet_tests::canonical_cards_match_checks_through_both_recipients_and_replay();
    crate::flying_activation_card_packet_tests::adventure_divisions_exile_permission_and_haste_are_exact(
    );
    compare("compliance/cases/foundation/02-casting/adventure-sorcery-exiles-and-casts-main.mtg");
    compare("compliance/cases/foundation/02-casting/adventure-instant-pumps-and-exiles.mtg");
}

#[test]
fn chosen_discard_costs_agree_through_player_view() {
    crate::menace_metalcraft_packet_tests::assert_neonate_contract();
    crate::escape_foundation_tests::escape_cost_variants_agree_through_player_view(
        &mut execute_source_with_path,
    );
    compare("compliance/cases/foundation/04-mana/activated-discard-chosen-card-cost.mtg");
    compare("compliance/cases/sets/ODY/tireless-tribe.mtg");
}

#[test]
fn choosing_one_or_both_modes_agrees_through_player_view() {
    crate::tribal_legend_packet_review_tests::mightstone_modes_duration_targets_and_mana_restriction();
    crate::meld_metalcraft_packet_tests::mishra_requires_three_distinct_modes_and_valid_typed_targets();
    for case in ["first", "second", "both"] {
        compare(&format!(
            "compliance/cases/foundation/05-effects/choose-one-or-both-{case}.mtg"
        ));
    }
    compare("compliance/cases/sets/GRN/crush-contraband.mtg");
}

#[test]
fn repeated_printed_keywords_agree_through_player_view() {
    crate::flash_cleanup_foundation_tests::soar_agrees_through_both_recipients();

    crate::player_view_afterlife_tests::afterlife_foundations_agree_through_player_view();
    crate::fading_foundation_tests::blastoderm_entry_upkeeps_and_shroud_agree_through_both_recipients();

    crate::backup_foundation_tests::assert_foundations();
    crate::morph_phyrexian_packet_tests::both_flyers_refuse_ground_blockers();
    crate::player_view_creature_type_tests::cover_of_darkness_agrees_through_player_view();
    compare("compliance/cases/foundation/03-combat/reach-blocks-flying.mtg");
    compare("compliance/cases/foundation/03-combat/vigilance-attacks-untapped.mtg");
}

#[test]
fn optional_empty_partition_agrees_through_player_view() {
    compare("compliance/cases/sets/2ED/raging-river.mtg");
    let relative =
        "compliance/cases/foundation/03-combat/raging-river-mismatched-pile-rejects-blocker.mtg";
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read(root.join(relative)).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute_source_with_path(&source, relative, path);
        assert_eq!(
            result.code,
            1,
            "{path:?}: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
}
#[test]
fn suspend_continuations_agree_through_player_view() {
    crate::bolster_suspend_packet_tests::plunder_suspend_agrees_with_recipient();
    crate::bolster_suspend_packet_tests::plating_suspend_agrees_with_recipient();
    crate::bolster_suspend_packet_tests::search_suspend_agrees_with_recipient();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = [
        "foundation/02-casting/suspend-blue-spell",
        "foundation/02-casting/suspend-last-counter-cast",
        "foundation/02-casting/suspend-last-counter-decline",
        "sets/PLC/giant-dustwasp",
        "sets/TSP/corpulent-corpse",
        "sets/TSP/durkwood-baloth",
        "sets/TSP/errant-ephemeron",
    ]
    .map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("case source");
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
}
#[test]
fn connive_sequence_and_phase_out_agree_through_player_view() {
    learn::assert_branches_and_exemplars_agree();
    let cases = [
        "foundation/05-effects/connive-nonland",
        "foundation/05-effects/connive-land-near-miss",
        "foundation/05-effects/connive-x-subset",
        "foundation/05-effects/connive-next-turn-phase-in",
        "foundation/05-effects/connive-zero-targets",
        "sets/NCC/change-of-plans",
    ];
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = cases.map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("canonical connive case");
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
}
#[test]
fn returned_permanent_then_surveil_agrees_through_player_view() {
    crate::attached_return_packet_tests::return_foundations_agree_through_both_recipients();
    crate::mana_freeze_lock_packet_tests::mindwhisker_threshold_tracks_own_graveyard_and_optional_surveil();
    crate::mana_freeze_lock_packet_tests::rush_normal_and_awaken_costs_targets_and_haste_are_distinct();

    return_spell::assert_return_and_surveil();
    crate::awaken_foundation_tests::awaken_foundations_and_exemplars_agree_through_serialized_player_views();
}
#[test]
fn committed_amass_selections_agree_through_player_view() {
    compare("compliance/cases/foundation/05-effects/amass-orcs-existing-army.mtg");
    compare("compliance/cases/sets/LTR/saruman-s-trickery.mtg");
}
#[test]
fn departed_number_choosers_agree_through_player_view() {
    compare("compliance/cases/foundation/01-life/replace-departed-number-chooser.mtg");
}
#[test]
fn drawn_card_life_settlement_agrees_through_player_view() {
    compare("compliance/cases/sets/LEG/sylvan-library.mtg");
}
#[test]
fn returned_swamp_costs_agree_through_player_view() {
    crate::attached_return_packet_tests::return_counterexamples_agree_through_both_recipients();
    compare("compliance/cases/sets/VIS/infernal-harvest.mtg");
}
#[test]
fn combined_mechanics_ninjutsu_player_view_matches_native() {
    crate::tribal_legend_packet_review_tests::splinter_sneak_payment_menace_and_other_ninjas();
    for case in [
        "ninjutsu-hand-tapped-attacking",
        "ninjutsu-returns-to-owner",
        "ninjutsu-after-damage",
        "ninjutsu-end-of-combat",
    ] {
        compare(&format!("compliance/cases/foundation/03-combat/{case}.mtg"));
    }
}
#[test]
fn combined_mechanics_mutate_player_view_matches_native() {
    for case in [
        "mutate-normal-cast",
        "mutate-over",
        "mutate-under",
        "mutate-repeated",
        "mutate-separates",
        "mutate-graveyard-permission",
        "mutate-invalid-target",
        "mutate-no-entry",
    ] {
        compare(&format!(
            "compliance/cases/foundation/02-casting/{case}.mtg"
        ));
    }
}
#[test]
fn combined_mechanics_rebound_player_view_matches_native() {
    for case in [
        "rebound-hand-instant",
        "rebound-hand-sorcery",
        "rebound-declined",
        "rebound-free-x",
        "rebound-free-x-untargeted",
    ] {
        compare(&format!(
            "compliance/cases/foundation/02-casting/{case}.mtg"
        ));
    }
}
#[test]
fn combined_mechanics_recipient_graph_reconstructs_independent_roots() {
    crate::player_view_afterlife_tests::afterlife_death_trigger_and_tokens_rebuild_for_both_recipients();
    combined_roots::reconstruct();
}
#[test]
fn choose_two_basic_land_search_agrees_through_player_view() {
    crate::evolve_land_count_packet_tests::adventure_search_restrictions_and_exile_permission();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = [
        "foundation/05-effects/choose-two-search-decline",
        "foundation/05-effects/choose-two-search-food",
        "foundation/05-effects/choose-two-search-human",
        "foundation/05-effects/choose-two-search-nonbasic-near-miss",
        "sets/WOE/return-from-the-wilds",
    ]
    .map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("canonical modal search case");
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
}
#[test]
fn ascend_and_destroy_surveil_agree_through_player_view() {
    crate::tribal_legend_packet_review_tests::hivelord_creature_controller_and_source_departure();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut cases = [
        "foundation/ascend/artifact-permanent",
        "foundation/ascend/before-state-based-actions",
        "foundation/ascend/instant-resolution",
        "foundation/ascend/nine-near-miss",
        "foundation/ascend/persistent-blessing",
        "foundation/ascend/sorcery-resolution",
        "foundation/ascend/spell-nine-near-miss",
        "foundation/ascend/ten-permanents",
        "foundation/ascend/token-tenth",
        "foundation/ascend/without-ascend",
        "foundation/05-effects/destroy-creature-or-planeswalker-then-surveil",
        "sets/MOM/pile-on",
        "sets/RIX/dusk-charger",
    ]
    .map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("canonical mechanic case");
        (relative, source)
    })
    .to_vec();
    let removal = String::from_utf8(cases[10].1.clone()).unwrap();
    let indestructible = removal.replace(
        "card \"Jace Beleren\" as $walker { counters = {\"loyalty\": 8};",
        "card \"Darksteel Myr\" as $walker {",
    );
    assert_ne!(indestructible, removal);
    for (name, source) in [("destroy", removal), ("indestructible", indestructible)] {
        for (subset, selection) in [
            (
                "none",
                "ordered [];\n  A choose for $spell choice 0 = ordered [$kept, $discarded]",
            ),
            ("one", "ordered [$discarded]"),
            ("all", "ordered [$kept, $discarded]"),
        ] {
            let variant = source.replace("ordered [$discarded]", selection);
            cases.push((
                format!("destroy-surveil-{name}-{subset}.mtg"),
                variant.into_bytes(),
            ));
        }
    }
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
}
#[test]
fn populate_repetitions_copiable_values_and_soulshift_agree_through_player_view() {
    crate::player_view_afterlife_tests::afterlife_exemplars_agree_through_player_view();
    crate::menace_metalcraft_packet_tests::assert_soulshift_contract();
    compare_rejection("compliance/cases/foundation/05-effects/populate-copied-ability.mtg");
    for case in [
        "populate-repeat-independent",
        "populate-copiable-values",
        "populate-after-exile",
        "populate-after-exile-choice",
        "populate-zero",
        "attached-wall-addition",
        "attached-citizen-defender-characteristics",
        "attached-treefolk-characteristics",
        "soulshift-multiple-instances",
        "soulshift-target-leaves-before-resolution",
        "soulshift-controller-not-owner",
        "soulshift-declines",
    ] {
        compare(&format!(
            "compliance/cases/foundation/05-effects/{case}.mtg"
        ));
    }
}
#[test]
fn next_spell_cascade_grants_agree_through_player_view() {
    compare_source(
        "concurrent-cascade-recast.mtg",
        crate::attached_effect_packet_tests::concurrent_cascade_recast_source().as_bytes(),
    );
    for case in [
        "attached-next-spell",
        "attached-next-spell-decline",
        "attached-next-spell-expiration",
    ] {
        compare(&format!(
            "compliance/cases/foundation/05-effects/{case}.mtg"
        ));
    }
}
#[test]
fn splice_and_waterbend_choices_survive_recipient_roots() {
    for case in [
        "foundation/02-casting/splice-arcane",
        "foundation/02-casting/splice-copy",
        "foundation/02-casting/splice-targeted",
        "foundation/04-mana/waterbend-resolution-paid",
        "foundation/04-mana/waterbend-resolution-declined",
        "foundation/04-mana/waterbend-activated-helpers",
        "foundation/04-mana/waterbend-self-unblockable",
    ] {
        compare(&format!("compliance/cases/{case}.mtg"));
    }
}
#[test]
fn local_zero_and_nonexistent_costs_have_distinct_cast_legality() {
    let template = r#"
compliance = 3;
id = "test.local_cost_presence";
case = "Local zero costs stay castable and nonexistent costs cannot be paid";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @spell { name = "Generic Cost Presence Spell"; COST types = [instant]; oracle_text = "You gain 1 life."; }
}
state {}
actions { A cast @spell as $spell; }
"#;
    for (cost, code) in [
        ("", 0),
        ("mana_cost = [];", 0),
        ("mana_cost = [generic 0];", 0),
        ("nonexistent_mana_cost = true;", 1),
    ] {
        let source = template.replace("COST", cost);
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_source_with_path(source.as_bytes(), "local-cost.mtg", path);
            assert_eq!(
                result.code,
                code,
                "{cost}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
    }
    let contradictory = template.replace(
        "COST",
        "nonexistent_mana_cost = true; mana_cost = [generic 0];",
    );
    assert!(crate::parse_input(&contradictory, "contradictory-cost.mtg").is_err());
}
#[path = "player_view_leveler_tests.rs"]
mod leveler;
#[test]
fn leveler_bands_and_timing_agree_through_player_view() {
    leveler::assert_bands_and_timing();
}
#[test]
fn structured_devoid_preserves_colorlessness_through_player_view() {
    devoid_regression::assert_colorlessness();
}

#[path = "surveil_player_view_tests.rs"]
mod surveil_sequences;

#[path = "explore_template_tests.rs"]
mod explore_templates;

#[test]
fn hypothetical_warp_zero_exiles_at_the_end_step() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "warp-zero-cost",
        include_bytes!("testdata/warp-zero-cost.mtg"),
        include_str!("testdata/warp-zero-cost.check"),
    )]);
}

#[test]
fn unprinted_repartee_operand_shapes_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "repartee-asymmetric-drain",
            include_bytes!("testdata/repartee-drain-original.mtg"),
            include_str!("testdata/repartee-drain-original.check"),
        ),
        (
            "unlabelled-repartee-asymmetric-pump",
            include_bytes!("testdata/repartee-pump-original.mtg"),
            include_str!("testdata/repartee-pump-original.check"),
        ),
    ]);
}

#[test]
fn retained_one_and_variable_monstrosity_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "monstrosity-one-original",
            include_bytes!("testdata/monstrosity-one-original.mtg"),
            include_str!("testdata/monstrosity-one-original.check"),
        ),
        (
            "monstrosity-variable-original",
            include_bytes!("testdata/monstrosity-variable-original.mtg"),
            include_str!("testdata/monstrosity-variable-original.check"),
        ),
    ]);
}

#[test]
fn unprinted_zero_monstrosity_keeps_the_designation() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "monstrosity-zero",
        include_bytes!("testdata/monstrosity-zero.mtg"),
        include_str!("testdata/monstrosity-zero.check"),
    )]);
}

#[test]
fn unprinted_compound_damage_then_draw_agrees_through_player_view() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "compound-damage-then-two-draws",
        include_bytes!("testdata/spell-damage-then-draw-original.mtg"),
        include_str!("testdata/spell-damage-then-draw-original.check"),
    )]);
}

#[test]
fn cleave_removes_a_granted_keyword_but_preserves_the_pump() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "cleave-cleaved-effect-original",
        include_bytes!("testdata/cleave-cleaved-effect-original.mtg"),
        include_str!("testdata/cleave-cleaved-effect-original.check"),
    )]);
}

#[test]
fn distinct_replicate_instances_and_cost_shapes_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "replicate-fixed-mana-variants-original",
            include_bytes!("testdata/replicate-fixed-mana-variants-original.mtg"),
            include_str!("testdata/replicate-fixed-mana-variants-original.check"),
        ),
        (
            "replicate-independent-instances-original",
            include_bytes!("testdata/replicate-independent-instances-original.mtg"),
            include_str!("testdata/replicate-independent-instances-original.check"),
        ),
    ]);
}

#[test]
fn buyback_payment_and_resolution_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = [
        "foundation/02-casting/buyback-mana-paid",
        "foundation/02-casting/buyback-mana-unpaid",
        "foundation/02-casting/buyback-countered",
        "foundation/02-casting/buyback-all-targets-illegal",
        "sets/TMP/searing-touch",
    ]
    .map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("buyback case");
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
}

#[test]
fn entwine_modes_and_payment_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = [
        "foundation/02-casting/entwine-single-modes",
        "foundation/02-casting/entwine-mana-paid",
        "sets/5DN/rain-of-rust",
        "sets/5DN/abuna-s-chant",
        "sets/DST/barbed-lightning",
        "sets/MH2/flourishing-strike",
    ]
    .map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("entwine case");
        (relative, source)
    });
    let invalid = ["entwine-mana-insufficient", "entwine-wrong-color"].map(|case| {
        let relative = format!("compliance/cases/foundation/02-casting/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("entwine refusal case");
        (relative, source)
    });
    let sources = cases
        .iter()
        .chain(&invalid)
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
    for (relative, source) in invalid {
        let native = run(&source, &relative, ExecutionPath::Native);
        let recipient = run(&source, &relative, ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            1,
            "native {relative}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(recipient.code, native.code, "recipient {relative}");
        assert!(
            String::from_utf8_lossy(&native.output).contains("cannot_pay"),
            "native {relative}"
        );
        assert!(
            String::from_utf8_lossy(&recipient.output).contains("no payment"),
            "recipient {relative}"
        );
    }
}

#[test]
fn splice_mana_and_host_selection_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = [
        "sets/BOK/vital-surge",
        "sets/CHK/desperate-ritual",
        "foundation/02-casting/splice-unpaid",
    ]
    .map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("splice case");
        (relative, source)
    });
    let invalid = [
        "splice-wrong-zone",
        "splice-other-hand",
        "splice-non-arcane",
    ]
    .map(|case| {
        let relative = format!("compliance/cases/foundation/02-casting/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("splice refusal case");
        (relative, source)
    });
    let sources = cases
        .iter()
        .chain(&invalid)
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
    for (relative, source) in invalid {
        let native = run(&source, &relative, ExecutionPath::Native);
        let recipient = run(&source, &relative, ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            1,
            "native {relative}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            1,
            "recipient {relative}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert!(!native.output.is_empty() && !recipient.output.is_empty());
    }
}

#[test]
fn scavenge_payment_and_last_known_power_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let load = |case: &str| {
        let relative = format!("compliance/cases/foundation/scavenge/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("scavenge case");
        (relative, source)
    };
    let cases = [
        "zero-cost",
        "paid-cost",
        "exile-is-cost",
        "zero-power",
        "negative-power",
        "last-known-power",
        "target-departed",
    ]
    .map(load);
    let invalid = [
        "reject-foreign-graveyard",
        "reject-noncreature",
        "reject-unpaid",
        "reject-opponent-turn",
    ]
    .map(load);
    let sources = cases
        .iter()
        .chain(&invalid)
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
    for (relative, source) in invalid {
        let native = run(&source, &relative, ExecutionPath::Native);
        let recipient = run(&source, &relative, ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            1,
            "native {relative}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(recipient.code, native.code, "recipient {relative}");
        assert!(!native.output.is_empty(), "native {relative}");
        assert!(!recipient.output.is_empty(), "recipient {relative}");
    }
}

#[test]
fn overload_forms_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let load = |case: &str| {
        let relative = format!("compliance/cases/foundation/02-casting/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("overload case");
        (relative, source)
    };
    let cases = [
        "overload-all-controlled",
        "overload-hexproof-targetless",
        "overload-normal-single-target",
        "overload-normal-fizzles",
        "overload-resolution-subjects",
        "overload-no-subjects",
        "overload-expires",
    ]
    .map(load);
    let invalid = ["overload-grant-hexproof", "overload-normal-grant-hexproof"].map(load);
    let sources = cases
        .iter()
        .chain(&invalid)
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
    for (relative, source) in invalid {
        let native = run(&source, &relative, ExecutionPath::Native);
        let recipient = run(&source, &relative, ExecutionPath::PlayerView);
        assert_eq!(native.code, 1, "native {relative}");
        assert_eq!(recipient.code, native.code, "recipient {relative}");
        assert!(
            !native.output.is_empty() && !recipient.output.is_empty(),
            "{relative}"
        );
    }
}

#[test]
fn kicker_spell_branches_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = [
        "foundation/02-casting/kicker-spell-draw",
        "foundation/02-casting/kicker-spell-draw-unpaid",
        "sets/ZNR/field-research",
    ]
    .map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("kicker case");
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
}

#[test]
fn rampage_grants_and_combat_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = [
        "foundation/03-combat/rampage-one-blocker-no-pump",
        "foundation/03-combat/rampage-counts-blockers-beyond-first",
        "foundation/03-combat/rampage-expires-at-end-of-turn",
        "sets/LEG/frost-giant",
        "sets/LEG/rapid-fire",
    ]
    .map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("rampage case");
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        compare_source_using(&relative, &source, &mut run);
    }
}

#[test]
fn battlefield_entry_subjects_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/testdata"));
    let cases = ["primal-forcemage", "good-fortune-unicorn"].map(|case| {
        let relative = format!("{case}.mtg");
        let source = std::fs::read(root.join(&relative)).expect("entry subject case");
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let oracle: Vec<vizier_content_magic::CardSource> = [
        r#"{"oracle_id":"0daed54c-ced9-4910-b62f-693f25190607","name":"Primal Forcemage","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Elf Shaman","power":"2","toughness":"2","oracle_text":"Whenever another creature you control enters, that creature gets +3/+3 until end of turn."}"#,
        r#"{"oracle_id":"1e0cdff3-3ec5-41fc-8053-f072bae156b3","name":"Good-Fortune Unicorn","layout":"normal","mana_cost":"{1}{G}{W}","type_line":"Creature — Unicorn","power":"2","toughness":"2","oracle_text":"Whenever another creature you control enters, put a +1/+1 counter on that creature."}"#,
    ].into_iter().map(|line| serde_json::from_str(line).unwrap()).collect();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle)
        .expect("focused Oracle fixture compiler");
    for (relative, source) in cases {
        let native = run(&source, &relative, ExecutionPath::Native);
        let recipient = run(&source, &relative, ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{relative}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(recipient.code, native.code, "{relative}");
        assert_eq!(recipient.output, native.output, "{relative}");
        let check = std::fs::read_to_string(root.join(relative.replace(".mtg", ".check"))).unwrap();
        let output = String::from_utf8_lossy(&native.output);
        for fact in check.lines().filter(|line| !line.is_empty()) {
            assert!(
                output.lines().any(|line| line == fact),
                "{relative}: missing {fact}\n{output}"
            );
        }
    }
}

#[test]
fn node_prepared_entry_and_cast_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let relative = "compliance/cases/foundation/05-effects/prepared-entry.mtg";
    let source = std::fs::read(root.join(relative)).unwrap();
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(r#"{"oracle_id":"5ba7abbc-f6e8-40c2-800b-11efd10cca5b","name":"Landscape Painter // Vibrant Idea","layout":"prepare","keywords":["Prepared"],"card_faces":[{"name":"Landscape Painter","mana_cost":"{1}{U}","type_line":"Creature — Merfolk Wizard","power":"2","toughness":"1","oracle_text":"This creature enters prepared. (While it's prepared, you may cast a copy of its spell. Doing so unprepares it.)"},{"name":"Vibrant Idea","mana_cost":"{4}{U}","type_line":"Sorcery","oracle_text":"Draw two cards."}]}"#).unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[&source], &[oracle]).unwrap();
    let native = run(&source, relative, ExecutionPath::Native);
    let recipient = run(&source, relative, ExecutionPath::PlayerView);
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(recipient.code, native.code);
    assert_eq!(recipient.output, native.output);
    let check = std::fs::read_to_string(root.join(relative.replace(".mtg", ".check"))).unwrap();
    let output = String::from_utf8_lossy(&native.output);
    for fact in check.lines().filter(|line| !line.is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

#[test]
fn node_movement_arrivals_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = ["control", "meld-components", "token-and-draw"].map(|case| {
        let relative = format!("compliance/cases/foundation/move-successors/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).unwrap();
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_slice())
        .collect::<Vec<_>>();
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(r#"{"oracle_id":"6879f5ce-7a1b-4606-bad1-885779b0d456","name":"Cloudshift","layout":"normal","mana_cost":"{W}","type_line":"Instant","oracle_text":"Exile target creature you control, then return that card to the battlefield under your control."}"#).unwrap();
    let blur: vizier_content_magic::CardSource = serde_json::from_str(r#"{"oracle_id":"00b36996-43c6-42a5-892c-c7c8864cf973","name":"Blur","layout":"normal","mana_cost":"{2}{U}","type_line":"Instant","oracle_text":"Exile target creature you control, then return that card to the battlefield under its owner's control.\nDraw a card."}"#).unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &[oracle, blur]).unwrap();
    for (relative, source) in cases {
        let native = run(&source, &relative, ExecutionPath::Native);
        let recipient = run(&source, &relative, ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{relative}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(recipient.code, native.code, "{relative}");
        assert_eq!(recipient.output, native.output, "{relative}");
        let check = std::fs::read_to_string(root.join(relative.replace(".mtg", ".check"))).unwrap();
        let output = String::from_utf8_lossy(&native.output);
        for fact in check.lines().filter(|line| !line.is_empty()) {
            assert!(
                output.lines().any(|line| line == fact),
                "{relative}: missing {fact}\n{output}"
            );
        }
    }
}

#[path = "switch_power_player_view_tests.rs"]
mod switch_power;

#[path = "single_base_player_view_tests.rs"]
mod single_base;

#[path = "block_capacity_player_view_tests.rs"]
mod block_capacity;

#[path = "temp_attack_player_view_tests.rs"]
mod temp_attack;

#[path = "defender_exception_player_view_tests.rs"]
mod defender_exception;

#[path = "toughness_damage_player_view_tests.rs"]
mod toughness_damage;
