use super::*;
use vizier_magic::state::{EffectKind, RulesSource};

fn check_group(
    source: &str,
    subject: &str,
    source_alias: Option<&str>,
    stats: (i64, i64),
    expected_effects: usize,
    keyword: Option<&str>,
) {
    let parsed = parse_input(source, "grouped-continuous.mtg").unwrap();
    let pack = compile_fixture_pack(&parsed).unwrap();
    let keyword = keyword.map(|name| pack.catalog().registries.keywords.id_for(name).unwrap());
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    let engine = &result.fixture.engine;
    let effects = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::EffectCreated(effect)
                if matches!(effect.kind, EffectKind::Continuous(_)) =>
            {
                Some(effect)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(effects.len(), expected_effects);
    let grouped = effects
        .iter()
        .filter(
            |effect| matches!(&effect.kind, EffectKind::Continuous(value) if value.parts.len() > 1),
        )
        .collect::<Vec<_>>();
    assert_eq!(
        grouped.len(),
        1,
        "one grouped effect per resolution request"
    );
    let effect = grouped[0];
    let EffectKind::Continuous(continuous) = &effect.kind else {
        unreachable!()
    };
    assert_eq!(continuous.parts.len(), 2);
    assert_ne!(continuous.parts[0].operation, continuous.parts[1].operation);
    let mut end = 0;
    for part in &continuous.parts {
        assert_eq!(part.timestamp, effect.created_at);
        assert_eq!(part.capture_range.start, end);
        let captures = part.captures(&effect.captured).unwrap();
        assert_eq!(captures.first(), effect.captured.first());
        end = part.capture_range.end;
    }
    assert_eq!(usize::from(end), effect.captured.len());
    if let Some(source_alias) = source_alias {
        assert_eq!(
            effect.source,
            RulesSource::Object(ObjectReference::Live(result.fixture.objects[source_alias]))
        );
    }
    let characteristics = engine
        .current_characteristics(result.fixture.objects[subject])
        .unwrap();
    assert_eq!(characteristics.power.unwrap().get(), stats.0);
    assert_eq!(characteristics.toughness.unwrap().get(), stats.1);
    if let Some(keyword) = keyword {
        assert!(characteristics.keywords.contains(&keyword));
    }
}

macro_rules! group_case {
    ($name:ident, $path:literal, $subject:literal, $source:literal, $stats:expr, $effects:literal, $keyword:expr) => {
        #[test]
        fn $name() {
            check_group(
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../compliance/cases/sets/",
                    $path
                )),
                $subject,
                Some($source),
                $stats,
                $effects,
                $keyword,
            );
        }
    };
}

#[test]
fn factory_groups_type_and_stats_but_keeps_the_next_activation_separate() {
    crate::aura_corpus_review_tests::attached_grants_use_creature_controller_and_existing_characteristics();

    crate::persist_station_packet_review_tests::frigate_agrees_through_both_recipients();
    check_group(
        include_str!("../../../compliance/cases/sets/ATQ/mishras-factory.mtg"),
        "factory",
        Some("factory"),
        (3, 3),
        2,
        None,
    );
}
#[test]
fn statue_groups_distinct_power_and_toughness_with_its_type_change() {
    crate::read_ahead_foundation_tests::domain_capture_and_expiration_agree_through_both_recipient_roots();
    crate::persist_station_packet_review_tests::frigate_thresholds_are_exact();
    check_group(
        include_str!("../../../compliance/cases/sets/2ED/jade-statue.mtg"),
        "statue",
        Some("statue"),
        (3, 6),
        1,
        None,
    );
}
#[test]
fn poltergeist_groups_type_and_mana_value_stats() {
    crate::hybrid_modifier_packet_tests::hybrid_payment_and_counter_restrictions();
    crate::persist_station_packet_review_tests::frigate_station_cost_restrictions_are_exact();
    check_group(
        include_str!("../../../compliance/cases/sets/ATQ/xenic-poltergeist.mtg"),
        "artifact",
        Some("xenic"),
        (3, 3),
        1,
        None,
    );
}
group_case!(
    avenger_groups_modal_stats_and_keyword,
    "ATQ/urzas-avenger.mtg",
    "avenger",
    "avenger",
    (3, 3),
    1,
    Some("Flying")
);

#[test]
fn berserk_groups_its_stat_and_keyword_parts() {
    crate::threshold_aura_packet_tests::fallen_ideal_stacks_pumps_and_keeps_only_flying_after_cleanup();
    crate::charm_packet_review_tests::resolve_flying_restriction_and_pump_duration();
    crate::snow_activation_packet_tests::draugr_stacks_and_menace_allows_two_blockers();
    crate::lord_packet_tests::commander_bands_and_paid_level_up_enforce_sorcery_timing();
    crate::infect_level_packet_tests::master_bands_lifelink_and_indestructible();
    crate::infect_level_packet_tests::master_rejects_non_sorcery_timing();
    crate::landwalk_packet_tests::constrictor_requires_black_and_expires_at_cleanup();
    crate::landwalk_packet_tests::wavewatch_level_up_is_sorcery_only_and_bands_are_inclusive();
    crate::landwalk_packet_tests::outcast_both_faces_pump_transform_and_expire();

    crate::leveler_regeneration_packet_tests::level_bands_and_sorcery_timing();
    crate::lifelink_card_packet_tests::level_up_requires_four_mana_and_sorcery_timing();

    crate::madness_magecraft_speed_packet_tests::magecraft_card_case_covers_instant_sorcery_casts_and_copy();
    crate::madness_magecraft_speed_packet_tests::magecraft_expires_and_ignores_other_controllers_casts();
    crate::madness_magecraft_speed_packet_tests::speed_cards_have_no_max_speed_bonus_before_four();
    crate::madness_magecraft_speed_packet_tests::burnout_still_has_single_strike_at_speed_three();
    crate::deathtouch_level_packet_tests::level_bands_are_inclusive_and_level_up_requires_sorcery_timing();
    crate::flying_regeneration_packet_tests::prowess_stacks_only_for_own_noncreatures_and_expires_at_cleanup();
    crate::flying_activation_card_packet_tests::combat_pumps_enforce_attacking_or_blocking_and_allow_either_controller();
    crate::equipment_packet_review_tests::flash_entry_and_paid_equip();
    crate::aura_split_second_packet_tests::every_split_second_spell_blocks_spells_and_nonmana_but_allows_mana();
    crate::aura_split_second_packet_tests::stonewood_pump_and_shroud_both_expire_at_cleanup();
    crate::aura_split_second_packet_tests::sudden_death_shrinks_until_cleanup_and_kills_indestructible_creatures();
    crate::flashback_packet_tests::evasion_rejects_only_the_block_and_flashback_exiles();
    crate::bushido_packet_tests::jade_avenger_bushido_triggers_once_and_only_for_the_blocked_instance();
    crate::horsemanship_ascend_packet_tests::riding_red_hare_requires_mounted_blockers_and_grants_both_stats();
    crate::ogw_devoid_activation_tests::paid_activations_resolve_before_menace_or_repeat_rejection(
    );
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets/2ED/berserk.mtg"
    ));
    let before_blocking = format!("{}}}\n", source.split("  B block [").next().unwrap());
    check_group(
        &before_blocking,
        "attacker",
        None,
        (4, 2),
        1,
        Some("Trample"),
    );
}

fn check_group_retirement(source: &str) {
    let parsed = parse_input(source, "group-retirement.mtg").unwrap();
    let pack = crate::CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Jade Statue",
        "Murder",
    ])
    .unwrap()
    .compile_fixture(&parsed)
    .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(result.report.category, CaseCategory::Legal);
    assert!(result.report.replay_checked);
    let engine = &result.fixture.engine;
    let created = engine.batches().iter().flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::EffectCreated(effect) if matches!(&effect.kind, EffectKind::Continuous(value) if value.parts.len() == 2) => Some(effect.id),
            _ => None,
        }).collect::<Vec<_>>();
    assert_eq!(created.len(), 1);
    assert!(
        engine
            .state()
            .active_effects()
            .all(|(id, _)| id != created[0])
    );
}

#[test]
fn grouped_parts_expire_together_after_checkpoint_restore() {
    crate::aura_death_corpus_review_tests::shades_form_repeat_and_cleanup();
    crate::aura_counter_damage_packet_tests::shield_expires_and_static_grant_ends_with_aura();
    crate::death_counter_packet_tests::raptor_activation_consumes_oil_stacks_and_expires();

    crate::charm_packet_review_tests::umezawa_targetless_life_and_both_stat_durations();
    crate::snow_hybrid_packet_review_tests::temporary_keywords_are_isolated_and_expire();
    crate::snow_hybrid_packet_review_tests::pumps_repeat_but_base_setting_does_not_add_and_both_expire();

    crate::snow_activation_packet_tests::temporary_grants_expire_and_centaur_resets_on_opponents_turn();
    crate::hybrid_modifier_packet_tests::source_activation_cases();
    crate::entry_reduction_packet_tests::each_canonical_reduction_expires_at_cleanup_and_gigapede_can_kill();

    crate::vigilance_token_packet_tests::paladin_effects_are_self_only_and_require_both_colors_each_time();
    crate::improvise_morbid_packet_tests::pumps_stack_only_on_source_and_expire();

    crate::pump_scry_packet_tests::pump_keyword_scry_foundation_expires_and_replays();
    crate::leveler_regeneration_packet_tests::assassin_modifiers_expire_and_mage_targets_players();
    crate::madness_card_packet_tests::madness_pumps_repeat_expire_and_once_limit_resets_per_instance();
    crate::madness_magecraft_speed_packet_tests::burnout_card_case_covers_progression_duration_and_double_strike();
    crate::madness_magecraft_speed_packet_tests::rootwalla_rejects_repeat_even_with_enough_mana();
    crate::flashback_packet_tests::temporary_keywords_and_both_stats_expire_at_cleanup();
    crate::team_pump_packet_tests::every_team_modifier_expires_without_removing_amass_counters();
    crate::team_pump_packet_tests::saga_grants_menace_to_the_whole_team_and_expires_it();
    crate::flying_activation_card_packet_tests::temporary_pumps_expire_and_tap_costs_require_a_ready_source();
    crate::horsemanship_ascend_packet_tests::riding_red_hare_expires_and_does_not_follow_a_returned_target();
    crate::typecycling_packet_tests::repeated_cougar_activations_expire_at_cleanup_after_restore();
    crate::defender_packet_tests::life_pumps_stack_only_on_their_source_and_expire();
    crate::bushido_packet_tests::cursed_ronin_repeated_pumps_require_black_and_expire();
    targeted_tap_grant::negative_power_grant_leaves_toughness_unchanged_and_expires();
    crate::changeling_packet_tests::artifact_creature_foundation_retains_prior_types_and_subtypes();
    crate::changeling_packet_tests::core_pays_all_colors_and_expires();

    crate::opponent_modifier_case_tests::assigned_toughness_modifiers_expire();
    check_group_retirement(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/05-effects/temporary-self-animation-expires.mtg"
    )));
}

#[test]
fn grouped_parts_leave_with_their_locked_recipient() {
    crate::aura_corpus_review_tests::aura_departure_restores_characteristics_and_removes_granted_trigger();

    crate::aura_counter_damage_packet_tests::granting_counter_binding_survives_aura_departure();
    crate::mentor_charm_review_tests::onslaught_grants_only_while_attacking_under_its_controller();
    crate::charm_packet_review_tests::alley_controller_restrictions_owner_hand_and_duration();
    crate::hybrid_modifier_packet_tests::target_and_choice_cases();
    crate::surveil_equipment_mana_packet_tests::batterskull_return_uses_owner_and_living_weapon_survives_source_departure();
    crate::assist_extort_packet_review_tests::goblin_war_party_modes_costs_and_snapshot_remain_distinct();
    crate::lifelink_card_packet_tests::madness_exiles_before_optional_cast_and_rain_locks_its_creatures();

    crate::team_pump_packet_tests::team_modifiers_do_not_extend_to_later_entries_or_new_incarnations();

    crate::deathtouch_level_packet_tests::bestow_cost_types_detachment_and_lost_target();
    crate::surveyed_land_packet_tests::helm_restriction_moves_with_equipment_and_ends_when_equipment_leaves();
    crate::megamorph_equipment_packet_tests::equipment_grants_only_its_printed_keywords_and_moves_them();
    crate::equipment_packet_review_tests::indestructibility_stays_on_the_equipment();
    crate::flashback_packet_tests::departing_flashback_targets_still_exile_the_spell();
    crate::entry_draw_aura_packet_tests::exact_bonuses_draw_once_and_only_while_attached();
    crate::defender_packet_tests::reach_is_paid_and_expires_at_cleanup();
    crate::typecycling_packet_tests::world_weary_modifier_ends_when_the_aura_leaves();
    crate::opponent_modifier_case_tests::assigned_power_modifiers_expire_and_coast_enters_tapped();
    check_group_retirement(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/05-effects/temporary-self-animation-source-leaves.mtg"
    )));
}

#[test]
fn skipped_continuous_effect_keeps_the_next_scheduled_identity_available() {
    crate::death_counter_packet_tests::sentry_threshold_counts_types_in_its_controllers_graveyard();

    crate::hybrid_modifier_packet_tests::temporary_modifiers_expire_and_stay_on_their_recipient();
    crate::threshold_evasion_packet_tests::threshold_counts_controller_cards_at_six_seven_and_eight(
    );

    crate::deathtouch_level_packet_tests::delirium_counts_own_distinct_types_and_updates_on_spell_resolution();
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/05-effects/activated-threshold-source-leaves.mtg"
    ));
    let parsed = parse_input(source, "departing-effect-recipient.mtg").unwrap();
    let pack = compile_fixture_pack(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    let created = result
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::EffectCreated(effect) => Some(&effect.kind),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        created
            .iter()
            .filter(|kind| matches!(kind, EffectKind::Continuous(_)))
            .count(),
        3
    );
    assert_eq!(
        created
            .iter()
            .filter(|kind| matches!(kind, EffectKind::DelayedTrigger(_)))
            .count(),
        1
    );
}
