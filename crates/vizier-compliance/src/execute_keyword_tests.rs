use super::*;

const GRANT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/05-effects/triggered-keyword-until-next-upkeep.mtg"
));
const ERHNAM: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/ARN/erhnam-djinn.mtg"
));
const ISLANDWALK_GRANT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/05-effects/grant-islandwalk-and-destroy-source-when-target-dies.mtg"
));
const SANDALS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/ARN/sandals-of-abdallah.mtg"
));
const EGG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/sets/ARN/rukh-egg.mtg"
));

#[test]
fn forestwalk_evidence_rejects_the_final_block_only_with_a_matching_land() {
    crate::combat_draw_packet_review_tests::fear_checks_blocker_color_and_artifact_type();
    crate::combat_draw_packet_review_tests::shroud_rejects_friendly_and_opposing_spells_and_abilities();

    crate::corpus_token_return_packet_tests::stalker_type_pump_flying_repeat_and_expiry();
    crate::corpus_token_return_packet_tests::vorine_provoke_is_optional_but_blocker_limit_is_mandatory();
    crate::death_counter_packet_tests::provoke_untaps_is_optional_and_requires_the_block();

    crate::charm_packet_review_tests::piracy_landwalk_discard_choice_and_stat_expiration();
    crate::bounded_flying_activation_packet_tests::every_assigned_flyer_rejects_a_ground_blocker_and_blocks_a_flyer();
    crate::resting_land_recruitment_packet_tests::exact_packet_cases_agree_through_player_view();
    crate::cast_token_transform_packet_tests::required_blockers_and_both_faces_block_capacity_are_enforced();
    crate::snow_activation_packet_tests::successful_effects_and_blocking_controls_are_observed();
    crate::kicker_mayhem_packet_review_tests::kavu_block_is_rejected_after_both_casts_and_attack_succeed();
    crate::renown_cascade_packet_tests::assigned_casting_and_activation_compositions();
    crate::treasure_undying_packet_tests::sightless_ghoul_cannot_block_even_after_undying();
    crate::artifact_regeneration_packet_tests::targets_costs_and_shields();
    crate::threshold_evasion_packet_tests::blocker_power_boundaries_and_toxic_six_are_exact();

    crate::token_improvise_packet_tests::coral_barrier_defender_and_created_squid_landwalk();

    crate::infect_level_packet_tests::juggernaut_requires_ready_attacker_but_not_newly_cast_or_tapped();
    crate::infect_level_packet_tests::blighted_agent_rejects_an_explicit_block();
    crate::landwalk_packet_tests::landwalk_depends_on_defending_player_and_wavewatch_level();
    crate::landwalk_packet_tests::crawler_protection_is_independent_of_forestwalk();

    crate::leveler_regeneration_packet_tests::hada_shroud_and_unblockability_follow_bands();
    crate::leveler_regeneration_packet_tests::regeneration_costs_and_one_shot_shields();
    crate::leveler_regeneration_packet_tests::ith_requires_an_attacker_and_preserves_noncombat_damage();
    crate::lifelink_card_packet_tests::princess_rejects_threshold_and_larger_current_power();

    crate::madness_magecraft_speed_packet_tests::burnout_menace_rejects_one_blocker_and_accepts_two(
    );
    crate::deathtouch_level_packet_tests::backup_blocker_restriction_rejects_only_the_block();
    crate::flying_only_packet_tests::assigned_blockers_reject_ground_and_reach_attackers();
    crate::flying_haste_packet_tests::nobilis_buffs_only_own_attackers_including_itself();
    crate::hexproof_summoning_packet_tests::stalker_rejects_ground_flying_and_mounted_blockers();
    crate::hexproof_summoning_packet_tests::yellow_scarves_require_mounted_blockers_and_cannot_block();
    crate::haste_card_packet_tests::bears_prove_hexproof_uncounterability_reach_trample_and_haste();
    crate::hybrid_keyword_packet_tests::each_landwalk_checks_only_the_defenders_land_types();
    crate::hybrid_keyword_packet_tests::vigilance_leaves_attacking_creatures_untapped_but_requires_readiness();
    crate::upkeep_transform_packet_tests::assigned_face_combat_restrictions_reject_only_when_applicable();
    crate::equipment_packet_review_tests::haste_and_targeting_reject_only_the_protected_target();

    crate::exalted_mana_packet_tests::knights_protection_checks_each_matching_source_and_allows_other_colors();
    crate::oracle_restriction_packet_tests::assert_packet_behavior();
    crate::entry_tapped_menace_packet_tests::embraal_bruiser_rejects_only_the_single_blocker_with_an_artifact();
    crate::equipment_keyword_packet_tests::reach_and_vigilance_are_granted_only_while_attached();
    crate::equipment_keyword_packet_tests::menace_rejects_one_blocker_and_allows_two();
    crate::equipment_keyword_packet_tests::mask_hexproof_distinguishes_own_and_opposing_spells_and_abilities();
    crate::bushido_buyback_packet_tests::protection_rejects_only_matching_targets_and_blockers();
    crate::exert_exhaust_packet_tests::scrapper_declines_exert_and_rejects_single_menace_blocker();
    crate::defender_packet_tests::every_catalog_defender_rejects_attacking();
    crate::defender_packet_tests::attacking_buff_follows_controller_and_stacks();
    crate::defender_packet_tests::unlimited_blocking_stops_every_attacker();
    assert_snarespinner_restrictions();
    assert_dryad_delirium_expires();
    crate::defender_keyword_packet_tests::printed_defenders_reject_attacks();
    crate::defender_keyword_packet_tests::flock_blocks_a_flyer_while_rampart_cannot();

    let compiler = crate::CasePackCompiler::new().unwrap();
    // Illegal-case observations omit intermediate outcomes. Guard against a
    // false pass from rejecting an earlier setup, choice or priority command.
    for source in [GRANT, ERHNAM] {
        for matching in [true, false] {
            let source = if matching {
                source.to_owned()
            } else {
                source.replace("card \"Forest\" as", "card \"Swamp\" as")
            };
            let parsed = parse_input(&source, "forestwalk-evidence.mtg").unwrap();
            let pack = compiler.compile_fixture(&parsed).unwrap();
            let input = elaborate_input(parsed, &pack).unwrap();
            let fixture = build_fixture(&input, pack.clone()).unwrap();
            let result = execute_fixture(fixture, &input).unwrap();
            assert_eq!(result.report.outcomes.len(), input.actions.len());
            assert_eq!(
                result.report.category,
                if matching {
                    CaseCategory::Illegal
                } else {
                    CaseCategory::Legal
                }
            );
            assert_eq!(
                result.report.diagnostic.as_deref(),
                matching.then_some("illegal_blocker")
            );
            let final_result = result.report.outcomes.last().unwrap().result();
            assert_eq!(
                final_result,
                if matching {
                    proto::ActionResult::Rejected
                } else {
                    proto::ActionResult::Committed
                }
            );
        }
    }
}

#[test]
fn granted_keyword_expires_at_the_controllers_next_upkeep() {
    crate::threshold_aura_packet_tests::threshold_keywords_and_temporary_grants_have_distinct_durations();
    crate::static_incubate_packet_review_tests::attacker_filters_costs_and_tokens();
    crate::hybrid_activation_packet_review_tests::hopper_flying_is_source_local_and_expires_at_cleanup();
    crate::hybrid_activation_packet_review_tests::weird_hybrid_pumps_stack_expire_and_cannot_save_zero_toughness();
    crate::corpus_snow_ward_packet_tests::thermopod_haste_expires_and_sacrifice_includes_itself_but_not_opponents();
    crate::cast_token_transform_packet_tests::recruit_counts_current_creatures_and_pump_expires_at_cleanup();
    crate::confluence_detain_packet_tests::drawbridge_grant_is_captured_controller_only_and_temporary();

    crate::turn_keyword_foundation_tests::exemplars_match_through_both_recipients();
    crate::turn_keyword_foundation_tests::active_turn_grants_only_to_source_through_both_recipients(
    );
    crate::turn_keyword_foundation_tests::inactive_turn_grants_nothing_through_both_recipients();
    crate::turn_keyword_foundation_tests::current_controller_not_owner_defines_your_turn_through_both_recipients();
    crate::turn_keyword_foundation_tests::changeling_composes_with_turn_keyword_through_both_recipients();
    crate::freerunning_foundation_tests::qualifying_damage_records_entitlement_before_casting();
    crate::renown_cascade_packet_tests::assigned_effect_expiration();
    crate::lord_packet_tests::captain_targeting_tracks_controller_other_instances_and_departure();
    crate::hellbent_activation_packet_tests::dragon_hellbent_changes_and_temporary_grants_expire();

    crate::improvise_morbid_packet_tests::artifact_evasion_and_protection_are_exact();

    crate::artifact_regeneration_packet_tests::swampwalk_and_cleanup();
    crate::splice_soulshift_packet_tests::hideous_laughter_modifies_both_sides_stacks_and_expires();
    crate::splice_soulshift_packet_tests::lifted_by_clouds_ordinary_cast_grants_flying_and_cleanup_removes_it();
    crate::deathtouch_level_packet_tests::deathtouch_activations_pay_repeat_and_expire();
    crate::exploit_foundation_tests::exploit_payoff_uses_strict_last_known_toughness_and_owners_hands();
    crate::exploit_foundation_tests::exploit_death_grants_haste_but_an_ordinary_death_only_adds_a_counter();
    crate::exploit_foundation_tests::exploit_choice_uses_controller_and_rejects_opponents_and_noncreatures();
    crate::exploit_foundation_tests::exploit_optional_creature_sacrifice_and_self_sacrifice_execute_and_replay();
    crate::exploit_foundation_tests::exploit_haste_survives_checkpoint_and_expires_at_cleanup();
    super::super::food_life_adventure_packet_tests::puny_snack_expires_and_a_fizzled_adventure_does_not_grant_exile_casting();
    super::super::food_life_adventure_packet_tests::hollow_scavenger_limit_is_per_instance_and_resets_on_the_opponents_turn();

    crate::hexproof_summoning_packet_tests::prowess_stacks_per_instance_ignores_near_misses_and_expires();
    crate::hybrid_card_packet_tests::status_faces_enforce_targets_costs_and_expiration();
    crate::hybrid_card_packet_tests::boros_grants_enable_fresh_attack_and_expire_at_cleanup();
    crate::flashback_adventure_packet_tests::desperate_parry_exiles_and_its_power_reduction_expires(
    );
    crate::flashback_adventure_packet_tests::gift_of_the_fae_exiles_and_both_grants_expire();
    crate::flying_activation_packet_tests::shroud_rejects_both_players_targets_and_repeated_grants_expire();
    crate::flying_activation_card_packet_tests::wind_dancer_flying_expires_and_can_target_opposing_or_self_creatures();
    crate::surveyed_land_packet_tests::urabrask_departure_ends_haste_and_future_tapped_entry_without_untapping();
    crate::equipment_packet_review_tests::recipient_keyword_departures();

    crate::flash_aura_centaur_packet_tests::centaur_flanking_expires_at_cleanup();
    crate::exert_exhaust_packet_tests::targeted_trample_expires_before_second_combat_damage();
    assert_reaper_foretell_restrictions();
    assert_kathari_flying_and_expiration();
    targeted_tap_grant::haste_cases_allow_tap_and_attack_then_expire();
    crate::changeling_packet_tests::war_spike_first_strike_expires_at_cleanup();

    let before_expiry = GRANT.replace("  B block [$guide -> $target];\n", "");
    let after_expiry = GRANT.replace(
        "  B block [$guide -> $target];",
        &format!(
            "  B block [];{}\n  B choose for $guide choice 0 = $target;",
            "\n  A pass priority;\n  B pass priority;".repeat(5)
        ),
    );
    for (source, active) in [(before_expiry, true), (after_expiry, false)] {
        let parsed = parse_input(&source, "keyword-expiry.mtg").unwrap();
        let pack = crate::compile_fixture_pack(&parsed).unwrap();
        let forestwalk = pack
            .catalog()
            .registries
            .keywords
            .id_for("Forestwalk")
            .unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack.clone()).unwrap();
        let result = execute_fixture(fixture, &input).unwrap();
        assert_eq!(result.report.category, CaseCategory::Legal);
        assert!(result.report.replay_checked);
        let engine = &result.fixture.engine;
        let target = result.fixture.objects["target"];
        if !active {
            let view = engine.project(result.fixture.players["B"]);
            assert_eq!(view.turn.active_player, Some(result.fixture.players["B"]));
            assert_eq!(view.turn.step, Some(vizier_magic::state::StepKind::Upkeep));
        }
        let actual = engine.current_characteristics(target).unwrap().keywords;
        assert_eq!(actual, if active { vec![forestwalk] } else { Vec::new() });
    }
}

#[test]
fn target_death_keyword_grant_prevents_blocking_only_with_a_matching_land() {
    crate::charm_packet_review_tests::funeral_landwalk_discard_choice_and_stat_expiration();
    crate::confluence_detain_packet_tests::scavenge_requires_graveyard_mana_and_sorcery_timing();
    crate::confluence_detain_packet_tests::canonical_scorpion_deathtouch_and_scavenge();

    crate::treasure_undying_packet_tests::undying_preserves_owner_and_second_death_stays_in_graveyard();
    crate::protection_card_packet_tests::canonical_cards_obey_every_protection_rule();
    crate::deathtouch_level_packet_tests::backup_hexproof_targets_self_other_and_expires();
    crate::hexproof_summoning_packet_tests::adept_hexproof_uses_controller_for_spells_and_abilities(
    );
    crate::hexproof_summoning_packet_tests::stalker_hexproof_uses_controller_for_spells_and_abilities();
    crate::hexproof_summoning_packet_tests::tyrant_hexproof_uses_controller_for_spells_and_abilities();
    crate::surveyed_land_packet_tests::helm_equips_for_two_and_only_its_wearer_requires_wall_blockers();
    crate::equipment_packet_review_tests::recipient_protection_targeting();

    crate::flash_aura_centaur_packet_tests::centaur_shroud_rejects_both_players_spells_and_abilities();
    crate::horsemanship_ascend_packet_tests::taoist_mystic_allows_ground_blockers_but_rejects_mounted_ones();
    assert_monkey_hexproof_restriction();
    let compiler = crate::CasePackCompiler::new().unwrap();
    for source in [ISLANDWALK_GRANT, SANDALS] {
        // Keep the portable death case short. Probe its grant before killing
        // the target, with the same blocker and only the land type changed.
        let source = source.replace(
            "owner = B; controller = B; zone = battlefield;",
            "owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn;",
        ).replace("state {", r#"state {
  card "Island" as $land { owner = B; controller = B; zone = battlefield; }
  card "Balduvian Bears" as $blocker { owner = B; controller = B; zone = battlefield; }
"#).replace(
            "  A cast \"Bilbo's Deadly Slice\" as $destroy targeting $target;",
            "  A attack [$target] at B hold;\n  B block [$blocker -> $target];",
        );
        for matching in [true, false] {
            let source = if matching {
                source.clone()
            } else {
                source.replace("card \"Island\" as $land", "card \"Swamp\" as $land")
            };
            let parsed = parse_input(&source, "target-death-keyword.mtg").unwrap();
            let pack = compiler.compile_fixture(&parsed).unwrap();
            let keyword = pack
                .catalog()
                .registries
                .keywords
                .id_for("Islandwalk")
                .unwrap();
            let input = elaborate_input(parsed, &pack).unwrap();
            let fixture = build_fixture(&input, pack.clone()).unwrap();
            let result = execute_fixture(fixture, &input).unwrap();
            assert_eq!(result.report.outcomes.len(), 3);
            assert_eq!(result.report.outcomes.len(), input.actions.len());
            assert!(
                result.report.outcomes[..2]
                    .iter()
                    .all(|outcome| outcome.result() == proto::ActionResult::Committed)
            );
            assert_eq!(
                result.report.category,
                if matching {
                    CaseCategory::Illegal
                } else {
                    CaseCategory::Legal
                }
            );
            assert_eq!(
                result.report.diagnostic.as_deref(),
                matching.then_some("illegal_blocker")
            );
            assert_eq!(
                result.report.outcomes[2].result(),
                if matching {
                    proto::ActionResult::Rejected
                } else {
                    proto::ActionResult::Committed
                }
            );
            if matching {
                assert!(
                    result
                        .fixture
                        .engine
                        .current_characteristics(result.fixture.objects["target"])
                        .unwrap()
                        .keywords
                        .contains(&keyword)
                );
            } else {
                // Successful blocking settles combat; the original target
                // dies and its object ID is no longer a live permanent.
                assert!(result.report.replay_checked);
            }
        }
    }
}

#[test]
fn scheduled_token_retains_its_flying_keyword_in_production() {
    use vizier_magic::state::CardSubstrate;
    crate::static_incubate_packet_review_tests::keyword_selection_and_blocking();
    crate::aura_packet_review_tests::mastery_uses_resolution_power_and_retains_tokens_after_source_departure();
    crate::aura_packet_review_tests::mastery_delayed_exile_ignores_other_tokens_created_by_the_same_source();
    crate::aura_packet_review_tests::mastery_zero_and_negative_power_create_no_tokens();
    crate::aura_packet_review_tests::mastery_repeated_activations_keep_separate_end_step_batches();
    crate::oil_counter_packet_review_tests::death_tokens_have_their_declared_characteristics_and_exile_does_not_trigger();
    crate::corpus_token_return_packet_tests::inquisitor_spirit_can_block_a_flyer_without_inheriting_lifelink();
    crate::corpus_token_return_packet_tests::death_token_uses_last_controller_and_exile_is_not_death();
    crate::death_counter_packet_tests::blisterpod_token_has_exact_characteristics_before_sacrificing();
    crate::death_counter_packet_tests::defender_and_flying_keywords_survive_oracle_composition();

    crate::cast_token_transform_packet_tests::cast_token_cases_agree_through_player_view();
    crate::professional_wrestler_packet_tests::assert_oracle_behavior();
    crate::entry_reduction_packet_tests::faerie_flying_refuses_ground_blockers_and_accepts_reach();
    crate::lord_packet_tests::catalog_lords_apply_keywords_only_to_the_selected_objects();
    crate::splice_other_cost_tests::other_splice_payments_execute_replay_and_preserve_unselected_resources();
    crate::splice_other_cost_tests::horobis_whisper_splices_then_casts_through_catalog_admission();
    crate::splice_other_cost_tests::singular_return_declined_life_and_resolution_time_condition_execute();
    crate::splice_soulshift_packet_tests::splice_is_optional_and_skill_can_be_cast_after_repeated_splicing();
    crate::treasure_undying_packet_tests::treasure_creation_waits_for_entry_trigger_and_mana_sacrifices_immediately();
    crate::treasure_undying_packet_tests::treasure_accepts_every_color_but_requires_an_untapped_token();
    crate::treasure_undying_packet_tests::innkeeper_excludes_self_opponents_and_noncreatures_and_repeats();
    crate::token_improvise_packet_tests::scion_tokens_have_exact_characteristics_and_colorless_sacrifice_mana();
    crate::token_improvise_packet_tests::skyspawner_flying_allows_reach_and_refuses_ground_blockers(
    );

    crate::entry_token_packet_tests::assert_entry_token_contract();

    crate::entry_token_packet_tests::token_flying_and_deathtouch_are_functional();
    crate::entry_token_packet_tests::entry_tokens_have_exact_counts_and_characteristics();

    crate::madness_magecraft_speed_packet_tests::regent_card_case_covers_progression_and_zombie();
    crate::madness_magecraft_speed_packet_tests::regent_does_not_create_a_zombie_on_the_opponents_end_step();

    crate::flying_only_packet_tests::assigned_flyers_reject_ground_blockers();
    crate::flying_only_packet_tests::catalog_oracle_combat();

    crate::flying_static_packet_tests::catalog_flying_and_vigilance_obey_combat_boundaries();
    crate::flying_haste_packet_tests::catalog_flying_rejects_ground_and_accepts_flying_and_reach();
    super::super::food_life_adventure_packet_tests::life_gain_creatures_have_flying_and_counters_follow_the_source_incarnation();
    crate::hexproof_summoning_packet_tests::summoning_hybrid_payment_count_control_and_flying_are_exact();

    crate::hybrid_keyword_packet_tests::lifelink_gains_for_the_controller_even_when_the_source_dies(
    );
    crate::hybrid_keyword_packet_tests::incubation_has_a_noncreature_front_and_requires_two_to_transform();
    crate::flying_activation_packet_tests::canonical_cards_keep_flying_and_reject_only_the_third_pump();
    crate::flying_regeneration_packet_tests::assigned_flyers_reject_ground_and_accept_reach_and_flying();
    crate::flying_restriction_packet_tests::catalog_flyers_enforce_evasion_and_block_restrictions();
    crate::flying_activation_card_packet_tests::intrinsic_flying_rejects_ground_but_accepts_flying_and_reach();
    crate::entry_draw_aura_packet_tests::flying_accepts_reach_or_flying_and_rejects_ground_blockers(
    );
    crate::dies_draw_flying_packet_tests::catalog_flyers_reject_ground_and_accept_flying_or_reach_blockers();
    crate::changeling_packet_tests::birthing_boughs_requires_four_mana_and_a_fresh_tap();
    assert_shell_dweller_restrictions();

    let parsed = parse_input(EGG, "scheduled-token-keyword.mtg").unwrap();
    let pack = crate::compile_fixture_pack(&parsed).unwrap();
    let flying = pack.catalog().registries.keywords.id_for("Flying").unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(result.report.category, CaseCategory::Legal);
    assert!(result.report.replay_checked);
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    let engine = &result.fixture.engine;
    let tokens = engine
        .state()
        .objects()
        .iter()
        .filter_map(|(id, object)| {
            matches!(
                object
                    .representation
                    .card_like()
                    .map(|card| &card.substrate),
                Some(CardSubstrate::Token { .. })
            )
            .then_some(id)
        })
        .collect::<Vec<_>>();
    let [token] = tokens.as_slice() else {
        panic!("expected one created token")
    };
    assert_eq!(
        engine.current_characteristics(*token).unwrap().keywords,
        vec![flying]
    );
    let view = engine.project(result.fixture.players["A"]);
    assert_eq!(view.turn.step, Some(vizier_magic::state::StepKind::End));
}

macro_rules! packet_case_source {
    ($path:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/sets/",
            $path,
            ".mtg"
        ))
    };
}

fn packet_actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn run_packet_case(
    compiler: &crate::CasePackCompiler,
    source: &str,
    card: &str,
) -> (crate::ExecutedFixture, usize) {
    let parsed = parse_input(source, "keyword-packet.mtg").unwrap();
    let pack = compiler
        .compile_fixture_with_candidates(&parsed, &[card.to_owned()])
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    (
        execute_fixture(fixture, &input).unwrap(),
        input.actions.len(),
    )
}

fn assert_packet_rejection(compiler: &crate::CasePackCompiler, source: &str, card: &str) {
    let (executed, count) = run_packet_case(compiler, source, card);
    assert_eq!(executed.report.category, CaseCategory::Illegal, "{card}");
    assert_eq!(executed.report.outcomes.len(), count, "{card}");
    let (last, setup) = executed.report.outcomes.split_last().unwrap();
    assert!(
        setup
            .iter()
            .all(|outcome| outcome.result() == proto::ActionResult::Committed)
    );
    assert_eq!(last.result(), proto::ActionResult::Rejected);
}

fn assert_snarespinner_restrictions() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Treetop Snarespinner",
        "Balduvian Bears",
        "Aven Envoy",
        "Mountain",
        "Swamp",
        "Forest",
        "Island",
        "Plains",
    ])
    .unwrap();
    let source = packet_actions(
        packet_case_source!("FDN/treetop-snarespinner"),
        "A activate $subject ability printed 3 choosing { target_group 1 = [$ally]; };",
    );
    let (legal, _) = run_packet_case(&compiler, &source, "Treetop Snarespinner");
    assert_eq!(
        legal.report.category,
        CaseCategory::Legal,
        "{:?}",
        legal.report
    );
    assert!(legal.report.replay_checked);
    let opposing_target = source.replace(
        "as $ally { owner = A; controller = A;",
        "as $ally { owner = B; controller = B;",
    );
    let opponent_turn = source
        .replace("active = A", "active = B")
        .replace("upcoming = [B, A]", "upcoming = [A, B]");
    let outside_main = source.replace(
        "phase = precombat_main; step = none;",
        "phase = ending; step = end;",
    );
    let nonempty_stack = packet_actions(
        &source,
        "A activate $subject ability printed 3 hold choosing { target_group 1 = [$ally]; };
         A activate $subject ability printed 3 choosing { target_group 1 = [$subject]; };",
    );
    for source in [opposing_target, opponent_turn, outside_main, nonempty_stack] {
        assert_packet_rejection(&compiler, &source, "Treetop Snarespinner");
    }
}

fn assert_reaper_foretell_restrictions() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Vengeful Reaper",
        "Aven Envoy",
        "Horned Turtle",
        "Mountain",
        "Swamp",
        "Forest",
        "Island",
        "Plains",
    ])
    .unwrap();
    let source = packet_case_source!("KHM/vengeful-reaper");
    let own_turn = packet_actions(source, "A activate $subject ability printed 2;");
    let (legal, _) = run_packet_case(&compiler, &own_turn, "Vengeful Reaper");
    assert_eq!(
        legal.report.category,
        CaseCategory::Legal,
        "{:?}",
        legal.report
    );
    assert!(legal.report.replay_checked);
    let subject = legal.fixture.objects["subject"];
    let object = legal
        .fixture
        .engine
        .state()
        .objects()
        .iter()
        .find_map(|(id, object)| (id.slot == subject.slot).then_some(object))
        .unwrap();
    assert_eq!(
        legal
            .fixture
            .engine
            .state()
            .active_instance()
            .regions
            .get(object.location.region)
            .unwrap()
            .kind,
        vizier_magic::state::ZoneKind::Exile
    );
    assert!(
        object
            .representation
            .card_like()
            .unwrap()
            .face
            .face_down
            .is_some()
    );
    assert_packet_rejection(
        &compiler,
        &own_turn.replace("active = A", "active = B"),
        "Vengeful Reaper",
    );
    let same_turn = packet_actions(
        source,
        "A activate $subject ability printed 2; A cast $subject;",
    )
    .replace(
        "phase = ending; step = end;",
        "phase = precombat_main; step = none;",
    )
    // Leave sufficient mana for the foretell cost after paying for the special action.
    .replace("colorless: 2", "colorless: 3, black: 1");
    assert_packet_rejection(&compiler, &same_turn, "Vengeful Reaper");
    let wrong_color = source
        .replace("card \"Swamp\" as $swamp", "card \"Mountain\" as $swamp")
        .replace(
            "  A attack [$subject] at B hold;\n  B block [$blocker -> $subject];\n",
            "",
        );
    assert_packet_rejection(&compiler, &wrong_color, "Vengeful Reaper");
    let flying_blocker = r#"card "Aven Envoy" as $blocker"#;
    assert!(source.contains(flying_blocker));
    assert_packet_rejection(
        &compiler,
        &source.replace(flying_blocker, r#"card "Horned Turtle" as $blocker"#),
        "Vengeful Reaper",
    );
}

fn assert_monkey_hexproof_restriction() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Hit-Monkey",
        "Aven Envoy",
        "Counterspell",
        "Taoist Hermit",
        "Unsummon",
        "Mountain",
        "Swamp",
        "Forest",
        "Island",
        "Plains",
    ])
    .unwrap();
    let generic =
        include_str!("testdata/foundation-06-stack-hexproof-spell-remains-targetable-mutation.mtg");
    let (generic_result, _) = run_packet_case(&compiler, generic, "Hit-Monkey");
    assert_eq!(generic_result.report.category, CaseCategory::Legal);
    assert!(generic_result.report.replay_checked);
    let source = include_str!("testdata/sets-MSC-hit-monkey-mutation.mtg");
    let source = packet_actions(
        source,
        "A cast $subject hold; A pass priority; B cast $counter_spell targeting $subject;",
    )
    .replace("green: 1, colorless: 3", "green: 1, colorless: 3, blue: 1")
    .replace("mana B = { blue: 1 };", "mana B = { blue: 2 };");
    for player in ["A", "B"] {
        let source = source.replace("state {", &format!(
            "state {{\n  card \"Unsummon\" as $bounce {{ owner = {player}; controller = {player}; zone = hand; }}\n"
        ));
        let actions = source
            .split_once("actions {")
            .unwrap()
            .1
            .trim_end_matches(['\n', '}']);
        let source = packet_actions(
            &source,
            &format!(
                "{actions}\n{}\n{player} cast $bounce targeting $subject;",
                if player == "B" {
                    "A pass priority;"
                } else {
                    ""
                },
            ),
        );
        if player == "B" {
            assert_packet_rejection(&compiler, &source, "Hit-Monkey");
        } else {
            let (legal, _) = run_packet_case(&compiler, &source, "Hit-Monkey");
            assert_eq!(
                legal.report.category,
                CaseCategory::Legal,
                "{:?}",
                legal.report
            );
            assert!(legal.report.replay_checked);
            assert_eq!(
                legal
                    .fixture
                    .engine
                    .state()
                    .active_instance()
                    .regions
                    .get(
                        legal
                            .fixture
                            .engine
                            .state()
                            .objects()
                            .iter()
                            .find_map(|(id, object)| (id.slot
                                == legal.fixture.objects["subject"].slot)
                                .then_some(object))
                            .unwrap()
                            .location
                            .region
                    )
                    .unwrap()
                    .kind,
                vizier_magic::state::ZoneKind::Hand,
            );
        }
    }
}

fn assert_shell_dweller_restrictions() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Thallid Shell-Dweller",
        "Mountain",
        "Swamp",
        "Forest",
        "Island",
        "Plains",
    ])
    .unwrap();
    let source = packet_case_source!("TSP/thallid-shell-dweller");
    let attack = packet_actions(source, "A attack [$subject] at B hold;").replace(
        "active = B; phase = ending; step = end;",
        "active = A; phase = precombat_main; step = none;",
    );
    assert_packet_rejection(&compiler, &attack, "Thallid Shell-Dweller");
    let insufficient = source.replace(
        "  A activate $subject ability printed 3;",
        "  A activate $subject ability printed 3;\n  A activate $subject ability printed 3;",
    );
    assert_packet_rejection(&compiler, &insufficient, "Thallid Shell-Dweller");
}

fn assert_kathari_flying_and_expiration() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Pestilent Kathari",
        "Scion of Ugin",
        "Horned Turtle",
        "Mountain",
        "Swamp",
        "Forest",
        "Island",
        "Plains",
    ])
    .unwrap();
    let source = packet_case_source!("CON/pestilent-kathari");
    let (before, _) = run_packet_case(&compiler, source, "Pestilent Kathari");
    assert_eq!(before.report.category, CaseCategory::Legal);
    assert_eq!(
        before
            .fixture
            .engine
            .current_characteristics(before.fixture.objects["subject"])
            .unwrap()
            .keywords
            .len(),
        3,
    );
    let expired = source.replace(
        "  B block [$blocker -> $subject, $second_blocker -> $unactivated];",
        "  B block [$blocker -> $subject, $second_blocker -> $unactivated];\n  B attack [] at A;",
    );
    let (after, _) = run_packet_case(&compiler, &expired, "Pestilent Kathari");
    assert_eq!(
        after.report.category,
        CaseCategory::Legal,
        "{:?}",
        after.report
    );
    assert!(after.report.replay_checked);
    assert_eq!(
        after
            .fixture
            .engine
            .current_characteristics(after.fixture.objects["subject"])
            .unwrap()
            .keywords
            .len(),
        2,
    );
    let flying_blocker = r#"card "Scion of Ugin" as $blocker"#;
    assert!(source.contains(flying_blocker));
    assert_packet_rejection(
        &compiler,
        &source.replace(flying_blocker, r#"card "Horned Turtle" as $blocker"#),
        "Pestilent Kathari",
    );
}

fn assert_dryad_delirium_expires() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Gnarlwood Dryad",
        "Memnite",
        "Annul",
        "Seal of Cleansing",
        "Aegis Turtle",
        "Mountain",
        "Swamp",
        "Forest",
        "Island",
        "Plains",
    ])
    .unwrap();
    let source = crate::with_test_definitions(
        packet_case_source!("EMN/gnarlwood-dryad"),
        "card @recover { name = \"Generic Graveyard Return\"; types = [instant]; abilities { spell move_target owner_hand from your graveyard card_type enchantment; } }",
    )
    .replace(
        "  B block [$blocker -> $subject];",
        "  B block [$blocker -> $subject];\n  A cast @recover as $recovery targeting $enchantment;",
    );
    let (after, _) = run_packet_case(&compiler, &source, "Gnarlwood Dryad");
    assert_eq!(
        after.report.category,
        CaseCategory::Legal,
        "{:?}",
        after.report
    );
    assert!(after.report.replay_checked);
    let subject = after.fixture.objects["subject"];
    let characteristics = after
        .fixture
        .engine
        .current_characteristics(subject)
        .unwrap();
    assert_eq!(characteristics.power.unwrap().get(), 1);
    assert_eq!(characteristics.toughness.unwrap().get(), 1);
}

#[test]
fn assert_prowler_mana_choices_and_tap_restrictions() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Leyline Prowler",
        "Aegis Turtle",
        "Reach Through Mists",
        "Savannah Lions",
        "Muck Rats",
        "Dwarven Trader",
        "Llanowar Elves",
        "Mountain",
        "Swamp",
        "Forest",
        "Island",
        "Plains",
    ])
    .unwrap();
    let source = packet_actions(
        packet_case_source!("WAR/leyline-prowler"),
        "A activate $subject ability printed 2 producing blue; A cast $spell;",
    );
    let original = r#"card "Reach Through Mists" as $spell"#;
    assert!(source.contains(original));
    for (color, spell) in [
        ("white", "Savannah Lions"),
        ("blue", "Reach Through Mists"),
        ("black", "Muck Rats"),
        ("red", "Dwarven Trader"),
        ("green", "Llanowar Elves"),
    ] {
        let source = source
            .replace(original, &format!("card \"{spell}\" as $spell"))
            .replace("producing blue", &format!("producing {color}"));
        let (legal, _) = run_packet_case(&compiler, &source, "Leyline Prowler");
        assert_eq!(legal.report.category, CaseCategory::Legal, "{color}");
        assert!(legal.report.replay_checked);
    }
    let tapped = packet_actions(
        &source,
        "A activate $subject ability printed 2 producing blue;
         A activate $subject ability printed 2 producing blue;",
    );
    assert_packet_rejection(&compiler, &tapped, "Leyline Prowler");
    let sick = packet_actions(&source,
        "A cast $subject; A activate $subject ability printed 2 producing blue;"
    ).replace(
        "card \"Leyline Prowler\" as $subject { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }",
        "card \"Leyline Prowler\" as $subject { owner = A; controller = A; zone = hand; }"
    ).replace("state {", "state { mana A = { colorless: 1, black: 1, green: 1 };");
    assert_packet_rejection(&compiler, &sick, "Leyline Prowler");
}

#[test]
fn spell_cast_source_pump_reentry_preserves_recipient_parity() {
    crate::fuse_foundation_tests::assert_cast_and_expiry();
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/spell-cast-source-pump-reentry", 0),
        (
            "foundation/02-casting/spell-cast-source-pump-reentry-new-cast",
            0,
        ),
    ]);
}

#[test]
fn hypothetical_adapt_zero_keeps_the_object_without_counters() {
    check_paired_keyword_fixture(
        "Adapt zero",
        include_bytes!("testdata/adapt-zero.mtg"),
        include_str!("testdata/adapt-zero.check"),
    );
}

#[test]
fn exert_without_a_tap_cost_accepts_an_already_tapped_source() {
    check_paired_keyword_fixture(
        "Exert an already tapped source",
        include_bytes!("testdata/exert-already-tapped.mtg"),
        include_str!("testdata/exert-already-tapped.check"),
    );
}

#[test]
fn hypothetical_riot_counter_preserves_innate_haste() {
    check_paired_keyword_fixture(
        "Riot counter with printed haste",
        include_bytes!("testdata/riot-innate-haste.mtg"),
        include_str!("testdata/riot-innate-haste.check"),
    );
}

#[test]
fn hypothetical_three_bloodthirst_instances_use_actual_damage() {
    check_paired_keyword_fixture(
        "two fixed Bloodthirst abilities and Bloodthirst X on the same creature",
        include_bytes!("testdata/bloodthirst-x-and-multiple-original.mtg"),
        include_str!("testdata/bloodthirst-x-and-multiple-original.check"),
    );
}

#[test]
fn bloodthirst_x_ignores_life_loss_and_nonopponent_damage() {
    check_paired_keyword_fixture(
        "Bloodthirst X without damage to opponents",
        include_bytes!("testdata/bloodthirst-variable-near-miss.mtg"),
        include_str!("testdata/bloodthirst-variable-near-miss.check"),
    );
}

#[test]
fn provoke_instances_on_one_source_each_require_a_blocker() {
    check_paired_keyword_fixture(
        "Two Provoke instances on one creature",
        include_bytes!("testdata/provoke-one-source-two-instances.mtg"),
        include_str!("testdata/provoke-one-source-two-instances.check"),
    );
}

#[test]
fn hypothetical_unearth_replacement_prevents_persist() {
    check_paired_keyword_fixture(
        "Unearth replaces a Persist creature's death",
        include_bytes!("testdata/persist-unearth-replacement.mtg"),
        include_str!("testdata/persist-unearth-replacement.check"),
    );
}

#[test]
fn kinship_ignores_a_shared_noncreature_subtype() {
    check_paired_keyword_fixture(
        "Kinship ignores a shared Equipment subtype",
        include_bytes!("testdata/kinship-equipment-subtype.mtg"),
        include_str!("testdata/kinship-equipment-subtype.check"),
    );
}

#[test]
fn exalted_instances_on_one_source_each_trigger() {
    check_paired_keyword_fixture(
        "Two exalted instances on one source",
        include_bytes!("testdata/exalted-double-original.mtg"),
        include_str!("testdata/exalted-double-original.check"),
    );
}

#[test]
fn storm_instances_on_one_spell_each_trigger() {
    check_paired_keyword_fixture(
        "Two storm instances on one spell",
        include_bytes!("testdata/storm-multiple-instances.mtg"),
        include_str!("testdata/storm-multiple-instances.check"),
    );
}

#[test]
fn hypothetical_storied_cards_keep_the_exact_threshold_proofs() {
    check_paired_keyword_fixture(
        "Three artifacts without a Storied source",
        include_bytes!("testdata/storied-without-keyword.mtg"),
        include_str!("testdata/storied-without-keyword.check"),
    );
    check_paired_keyword_fixture(
        "One artifact legendary Saga counts once",
        include_bytes!("testdata/storied-triple-overlap.mtg"),
        include_str!("testdata/storied-triple-overlap.check"),
    );
}

#[test]
fn hypothetical_sunburst_combinations_keep_their_counter_proofs() {
    let cases: [(&str, &[u8], &str); 5] = [
        (
            "Sunburst with kicker",
            include_bytes!("testdata/sunburst-additional-kicker.mtg"),
            include_str!("testdata/sunburst-additional-kicker.check"),
        ),
        (
            "Sunburst with evoke",
            include_bytes!("testdata/sunburst-alternative-evoke.mtg"),
            include_str!("testdata/sunburst-alternative-evoke.check"),
        ),
        (
            "Noncreature modular sunburst",
            include_bytes!("testdata/sunburst-modular-noncreature.mtg"),
            include_str!("testdata/sunburst-modular-noncreature.check"),
        ),
        (
            "Two sunburst instances",
            include_bytes!("testdata/sunburst-multiple-instances.mtg"),
            include_str!("testdata/sunburst-multiple-instances.check"),
        ),
        (
            "A copied sunburst spell",
            include_bytes!("testdata/sunburst-spell-copy.mtg"),
            include_str!("testdata/sunburst-spell-copy.check"),
        ),
    ];
    for (name, source, check) in cases {
        check_paired_keyword_fixture(name, source, check);
    }
}

fn check_paired_keyword_fixture(name: &str, source: &[u8], check: &str) {
    let mut run = crate::adapter::fixture_session_for_sources(&[source]).unwrap();
    let native = run(source, name, crate::ExecutionPath::Native);
    let recipient = run(source, name, crate::ExecutionPath::PlayerView);
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let observed = String::from_utf8(native.output).unwrap();
    for fact in check.lines() {
        if let Some(prefix) = fact.strip_suffix(" = absent;") {
            assert!(
                !observed.lines().any(|line| line.starts_with(prefix)),
                "{observed}"
            );
        } else {
            assert!(
                observed.lines().any(|line| line == fact),
                "missing {fact}: {observed}"
            );
        }
    }
}

#[test]
fn hypothetical_zero_cost_offspring_agrees_on_both_paths() {
    let source = include_str!("testdata/offspring-zero-cost-original.mtg");
    let expected = include_str!("testdata/offspring-zero-cost-original.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = run(
        source.as_bytes(),
        "zero-cost-offspring",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source.as_bytes(),
        "zero-cost-offspring",
        crate::ExecutionPath::PlayerView,
    );
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let output = String::from_utf8(native.output).unwrap();
    for fact in expected.lines().filter(|line| !line.is_empty()) {
        if let Some(expected_objects) = fact.strip_prefix("battlefield.objects = [") {
            let actual_objects = output
                .lines()
                .find_map(|line| line.strip_prefix("battlefield.objects = ["))
                .expect("battlefield objects");
            let mut actual: Vec<_> = actual_objects.trim_end_matches("];").split(", ").collect();
            let mut expected: Vec<_> = expected_objects
                .trim_end_matches("];")
                .split(", ")
                .collect();
            actual.sort_unstable();
            expected.sort_unstable();
            assert_eq!(actual, expected);
            continue;
        }
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}:\n{output}"
        );
    }
}
