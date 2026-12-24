use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{VERIFIED_CARD_SOURCES, compile_case_pack, local_card_input, read_base_sources};
use crate::parse_input;

const LOCAL: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/spec/vectors/valid/local-choice.mtg"
));
#[test]
fn local_card_uses_production_compiler() {
    crate::aura_draw_packet_tests::generic_aura_draw_overlay_has_complete_rules_text();
    crate::tribal_anthem_packet_review_tests::scion_shroud_covers_other_faeries_not_only_creatures(
    );
    crate::tribal_anthem_packet_review_tests::scion_rechecks_shroud_when_it_flashes_in_and_loses_it_on_departure();
    crate::tribal_anthem_packet_review_tests::multiple_scions_buff_and_protect_each_other();
    crate::tribal_anthem_packet_review_tests::each_printed_flyer_rejects_a_ground_blocker();
    crate::tribal_anthem_packet_review_tests::raptor_does_not_grant_lifelink_to_blockers_or_opponents();
    crate::tribal_anthem_packet_review_tests::aang_vigilance_does_not_extend_to_opponents();

    crate::ally_discount_packet_review_tests::every_ally_may_decline_its_own_entry_and_accept_later(
    );
    crate::ally_discount_packet_review_tests::printed_combat_abilities_constrain_legal_actions();
    crate::ally_discount_packet_review_tests::removal_discounts_require_the_selected_creature_and_colored_payment();
    crate::ally_discount_packet_review_tests::bounce_rejects_land_and_limits_its_discount_to_tapped_creatures();
    crate::ally_discount_packet_review_tests::bounce_does_not_draw_when_its_only_target_leaves();
    crate::returning_aura_packet_review_tests::aspect_grants_shroud_to_either_players_creature_and_returns();
    crate::returning_aura_packet_review_tests::spreading_algae_rejects_non_swamp_even_after_return(
    );
    crate::returning_aura_packet_review_tests::prosperous_pirates_makes_exactly_two_single_use_treasures();
    crate::reach_activation_packet_tests::flying_block_pumps_deal_boosted_damage_and_expire();
    crate::shadow_shroud_packet_tests::shadow_restricts_both_attacking_and_blocking();
    crate::shadow_shroud_packet_tests::immunity_shrouds_itself_and_only_the_enchanted_creature();
    crate::shadow_shroud_packet_tests::mongooses_shroud_rejects_both_players_and_abilities();
    crate::combat_investigate_packet_tests::required_attackers_and_prowess_use_catalog_text();
    crate::combat_investigate_packet_tests::shadow_and_source_counters_are_restricted();
    crate::flying_keyword_packet_tests::duplicate_prowess_combat_and_cleanup_agree_through_player_view();
    crate::flying_haste_packet_tests::prowess_repeats_only_for_own_noncreatures_and_expires();
    crate::flying_composition_packet_tests::printed_flying_and_entry_counters_are_real();
    crate::flying_composition_packet_tests::infect_to_creatures_uses_counters_and_proliferate_requires_blue();

    crate::haste_combat_packet_tests::hybrid_payments_and_damage();
    crate::exalted_mana_packet_tests::exalted_cards_buff_only_the_controlled_lone_attacker_and_expire();
    crate::escape_exalted_packet_tests::exalted_requires_own_lone_attacker_and_expires_for_each_catalog_source();
    crate::horsemanship_ascend_packet_tests::ascend_bonuses_require_ten_controlled_permanents_and_persist_below_ten();
    super::infect_keyword_tests::infect_mass_damage_selectors_preserve_required_and_excluded_keywords();
    super::deathtouch_keyword_tests::deathtouch_mass_damage_selectors_preserve_required_and_excluded_keywords();
    super::exalted_tests::exalted_resolves_on_a_creature_with_redundant_vigilance();
    super::prowess_tests::local_prowess_keyword_lowers_to_the_oracle_trigger();
    let input = parse_input(LOCAL, "local.mtg").expect("parse");
    let pack = compile_case_pack(&input.definitions).expect("compile overlay");
    let definition = pack
        .id_for_name("Compliance 1/1 Flyer")
        .expect("local definition");

    assert_eq!(pack.base_power_toughness(definition), Some((1, 1)));
    assert!(pack.has_keyword(definition, "Flying"));
    assert!(matches!(
        input.definitions[0].kind,
        Some(proto::local_definition::Kind::Card(_))
    ));
}

#[test]
fn threshold_self_pump_local_and_oracle_inputs_share_semantics() {
    crate::aura_draw_packet_tests::historic_uses_each_type_and_ignores_the_aura_departure();
    crate::bounded_flying_activation_packet_tests::pumps_accumulate_use_either_hybrid_color_and_expire();
    crate::bounded_flying_activation_packet_tests::snow_payment_requires_a_snow_source_and_expires(
    );
    crate::corpus_snow_ward_packet_tests::frostwalla_pump_limit_is_per_object_and_snow_payment_is_required();
    crate::treasure_undying_packet_tests::shade_pump_repeats_and_expires_at_cleanup();
    crate::treasure_undying_packet_tests::shade_pump_requires_black_mana_and_does_not_follow_undying();
    crate::reach_activation_packet_tests::archer_requires_green_and_discard_stacks_without_tapping_and_expires();
    crate::reach_activation_packet_tests::sloth_requires_two_mana_ready_untapped_source_and_keeps_counter();
    crate::shadow_shroud_packet_tests::pumps_repeat_require_their_color_and_expire();
    crate::shadow_shroud_packet_tests::threshold_tracks_controller_graveyard_and_turns_off();
    crate::flying_static_packet_tests::percher_restriction_pump_payment_repetition_and_expiration();
    crate::haste_combat_packet_tests::token_activation_boundaries();
    crate::flying_activation_packet_tests::pump_limits_count_pending_activations_and_reset_per_instance_next_turn();
    crate::flying_keyword_packet_tests::other_griffins_and_repeated_self_counters_agree_through_player_view();
    crate::flying_composition_packet_tests::imp_sacrifices_before_resolution_stacks_expires_and_can_sacrifice_itself();

    crate::changeling_packet_tests::fire_belly_rejects_only_the_third_paid_activation();
    crate::changeling_packet_tests::fire_belly_pump_expires_and_limit_resets_on_the_next_turn();
    crate::changeling_packet_tests::fire_belly_activation_limit_is_per_object();
    crate::defender_keyword_packet_tests::delirium_counts_distinct_types_in_its_controllers_graveyard();
    crate::defender_keyword_packet_tests::bulwark_bonus_ends_when_the_last_controlled_island_leaves(
    );

    let local_source = r#"
compliance = 3;
id = "test.threshold_self_pump_equivalence";
case = "local and Oracle threshold pumps share semantics";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @whelp {
    name = "Generic Threshold Whelp";
    colors = [red];
    types = [creature];
    subtypes = [dragon];
    power = 2;
    toughness = 3;
    abilities {
      activated self_pump_with_delayed_sacrifice 1 0 after_activations 4 {
        mana_cost = [colored red 1];
      }
    }
  }
}
state {}
actions {}
"#;
    let input = parse_input(local_source, "threshold-local.mtg").expect("parse local input");
    let ruleset = vizier_content_magic::default_ruleset().expect("ruleset");
    let local = local_card_input(&input.definitions[0])
        .expect("local compiler input")
        .compile(&ruleset)
        .expect("compile local input");
    let oracle = crate::oracle_fixture_compiler().compile_json_line(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000171","name":"Generic Threshold Flier","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Creature — Dragon","oracle_text":"Flying\n{R}: This creature gets +1/+0 until end of turn. If this ability has been activated four or more times this turn, sacrifice this creature at the beginning of the next end step.","power":"2","toughness":"3","keywords":["Flying"]}"#,
            &ruleset,
        )
        .expect("compile Oracle input");

    assert_eq!(local.abilities.len(), 2);
    assert_eq!(local.abilities.len(), oracle.abilities.len());
    for card in [&local, &oracle] {
        let group = card.abilities[0]
            .link
            .as_ref()
            .expect("linked ability")
            .group;
        assert!(
            card.abilities
                .iter()
                .all(|a| a.link.as_ref().is_some_and(|link| link.group == group))
        );
    }
    for (local, oracle) in local.abilities.iter().zip(&oracle.abilities) {
        // The local adapter retains its source effects and duration in the
        // spec; node lowering puts those semantics in the executable programs.
        let mut local_frame = local.spec.clone();
        let mut oracle_frame = oracle.spec.clone();
        local_frame.effects.clear();
        oracle_frame.effects.clear();
        local_frame.duration = None;
        oracle_frame.duration = None;
        assert_eq!(local_frame, oracle_frame);
        assert_eq!(local.program, oracle.program);
        assert_eq!(local.continuous_programs, oracle.continuous_programs);
        assert_eq!(
            local.link.as_ref().map(|l| &l.role),
            oracle.link.as_ref().map(|l| &l.role)
        );
        assert_eq!(local.condition_program, oracle.condition_program);
    }
}

#[test]
fn intrinsic_cant_block_local_and_oracle_inputs_share_semantics() {
    let source = include_str!("testdata/local-intrinsic-cant-block.mtg");
    let input = parse_input(source, "cant-block.mtg").unwrap();
    let ruleset = vizier_content_magic::default_ruleset().unwrap();
    let local = local_card_input(&input.definitions[1])
        .unwrap()
        .compile(&ruleset)
        .unwrap();
    let oracle = crate::oracle_fixture_compiler().compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000171","name":"Generic Intrinsic Restricted Blocker","layout":"normal","mana_cost":"","type_line":"Creature","oracle_text":"This creature can't block.","power":"2","toughness":"3","keywords":[]}"#,
        &ruleset,
    ).unwrap();
    assert_eq!(local.abilities.len(), 1);
    assert_eq!(local.abilities[0].spec, oracle.abilities[0].spec);
    assert_eq!(
        local.abilities[0].continuous_programs,
        oracle.abilities[0].continuous_programs
    );
    assert!(
        parse_input(
            &source.replace("static cant_block;", "static cant_block 1;"),
            "operand.mtg"
        )
        .is_err()
    );
}

#[test]
fn flying_only_local_and_oracle_inputs_share_semantics() {
    let source = include_str!("testdata/local-block-only-flying.mtg");
    let input = parse_input(source, "cant-block.mtg").unwrap();
    let ruleset = vizier_content_magic::default_ruleset().unwrap();
    let local = local_card_input(&input.definitions[1])
        .unwrap()
        .compile(&ruleset)
        .unwrap();
    let oracle = crate::oracle_fixture_compiler().compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000171","name":"Generic Flying-Only Blocker","layout":"normal","mana_cost":"","type_line":"Creature","oracle_text":"This creature can block only creatures with flying.","power":"2","toughness":"3","keywords":[]}"#,
        &ruleset,
    ).unwrap();
    assert_eq!(local.abilities.len(), 1);
    assert_eq!(local.abilities[0].spec, oracle.abilities[0].spec);
    assert_eq!(
        local.abilities[0].continuous_programs,
        oracle.abilities[0].continuous_programs
    );
    assert!(
        parse_input(
            &source.replace(
                "static can_block_only_flying;",
                "static can_block_only_flying 1;"
            ),
            "operand.mtg"
        )
        .is_err()
    );
}

fn two_color_local_mana_matches_oracle_and_rejects_duplicate_choices() {
    let source = include_str!("testdata/two-color-local-mana.mtg");
    let ruleset = vizier_content_magic::default_ruleset().unwrap();
    let input = parse_input(source, "mana-choice.mtg").unwrap();
    let local = local_card_input(&input.definitions[0])
        .unwrap()
        .compile(&ruleset)
        .unwrap();
    let oracle = crate::oracle_fixture_compiler().compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000171","name":"Generic Two Color Mana Source","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {U} or {G}.","keywords":[]}"#,
        &ruleset,
    ).unwrap();
    assert_eq!(local.abilities.len(), 1);
    // The Oracle ability lowers through nodes, which record no typed
    // effects; its activation and program are the local card's.
    assert_eq!(
        local.abilities[0].spec.activation,
        oracle.abilities[0].spec.activation
    );
    assert_eq!(local.abilities[0].program, oracle.abilities[0].program);
    assert!(
        parse_input(
            &source.replace("mana add blue or green", "mana add blue or blue"),
            "duplicate.mtg"
        )
        .is_err()
    );
    assert!(
        parse_input(
            &source.replace("mana add blue or green", "mana add blue or rainbow"),
            "unknown.mtg"
        )
        .is_err()
    );
}

#[test]
fn generated_unlimited_candidates_use_the_production_compiler() {
    crate::aura_draw_packet_tests::attached_attack_requirement_preserves_ability_and_controller_scope();
    crate::haste_combat_packet_tests::morph_and_end_step_boundaries();
    crate::madness_magecraft_speed_packet_tests::creature_damage_foundation_covers_positive_and_negative_recipient_paths();
    crate::madness_magecraft_speed_packet_tests::greeting_rejects_player_targets();
    crate::madness_magecraft_speed_packet_tests::fiery_temper_also_targets_creatures();
    crate::defender_packet_tests::any_target_damage_pays_mana_and_tap_and_checks_summoning_sickness(
    );
    crate::defender_keyword_packet_tests::morph_requires_its_exact_cost_and_restores_keywords();
    crate::defender_keyword_packet_tests::scratch_requires_one_mode_and_an_appropriate_target();

    super::targeted_damage_tests::creature_damage_target_domains_are_exact();
    let pack = compile_case_pack(&[]).expect("compile candidates");

    let sources = read_base_sources(VERIFIED_CARD_SOURCES.lines()).expect("published sources");
    let mut expected = sources
        .iter()
        .map(|source| {
            pack.id_for_oracle(&source.oracle_id)
                .expect("every canonical source is admitted")
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        expected.len(),
        sources.len(),
        "canonical source identities are distinct"
    );
    // Venture brings its typed dungeon definitions into the linked catalog, and
    // a card that makes an emblem brings the emblem's template. Every other
    // admitted definition must come from the canonical sources.
    expected.extend(pack.catalog().dungeons.keys().copied());
    expected.extend(
        pack.catalog()
            .cards
            .iter()
            .filter(|card| card.layout == vizier_content_magic::Layout::Emblem)
            .map(|card| card.id),
    );
    let actual = pack
        .catalog()
        .cards
        .iter()
        .map(|card| card.id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(actual, expected);
    assert!(pack.id_for_name("Ancestral Recall").is_some());
    assert!(pack.id_for_name("Pearled Unicorn").is_some());
    assert!(pack.id_for_name("Volcanic Island").is_some());
    assert!(pack.id_for_name("Mox Sapphire").is_some());
    assert!(pack.id_for_name("Wall of Swords").is_some());
    assert!(pack.id_for_name("Bog Wraith").is_some());
    assert!(pack.id_for_name("Giant Spider").is_some());
    assert!(pack.id_for_name("Serra Angel").is_some());
    assert!(pack.id_for_name("Ice Storm").is_some());
    assert!(pack.id_for_name("Stone Rain").is_some());
    assert!(pack.id_for_name("Sinkhole").is_some());
    assert!(pack.id_for_name("Disenchant").is_some());
    assert!(pack.id_for_name("Shatter").is_some());
    assert!(pack.id_for_name("Purelace").is_some());
    assert!(pack.id_for_name("Lifelace").is_some());
    assert!(pack.id_for_name("War Mammoth").is_some());
    assert!(pack.id_for_name("Wall of Air").is_some());
    assert!(pack.id_for_name("Aladdin's Ring").is_some());
    assert!(pack.id_for_name("Dragon Engine").is_some());
    assert!(pack.id_for_name("Righteousness").is_some());
    assert!(pack.id_for_name("Resurrection").is_some());
    assert!(pack.id_for_name("Sol Ring").is_some());
    assert!(pack.id_for_name("Dark Ritual").is_some());
    assert!(pack.id_for_name("Jump").is_some());
    assert!(pack.id_for_name("Psionic Blast").is_some());
    assert!(pack.id_for_name("Time Walk").is_some());
    assert!(pack.id_for_name("Castle").is_some());
    assert!(pack.id_for_name("Crusade").is_some());
    assert!(pack.id_for_name("Bad Moon").is_some());
    assert!(pack.id_for_name("Howl from Beyond").is_some());
    assert!(pack.id_for_name("Stream of Life").is_some());
}

#[test]
fn typed_local_operations_lower_without_oracle_prose() {
    crate::aura_draw_packet_tests::granted_flying_and_draw_end_with_the_aura_and_hand_count_follows_control();
    assert_composed_packet_lowering();

    let source = r#"
compliance = 3;
id = "test.typed_operations";
case = "typed local operations";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @pump {
    name = "Typed Pump"; mana_cost = [colored green 1]; types = [instant];
    abilities { spell pump_until_end_of_turn 3 3; }
  }
  card @elf {
    name = "Typed Mana Elf"; types = [creature]; power = 1; toughness = 1;
    abilities { mana add green; }
  }
  card @prism {
    name = "Typed Mana Prism"; types = [artifact];
    abilities { mana add any_color; }
  }
  card @counter {
    name = "Typed Counter"; mana_cost = [colored blue 2]; types = [instant];
    abilities { spell counter_target_spell; }
  }
  card @blocking_pump {
    name = "Typed Blocking Pump"; mana_cost = [colored white 1]; types = [instant];
    abilities { spell pump_until_end_of_turn 7 7 target blocking_creature; }
  }
  card @set_color {
    name = "Typed Color Setter"; mana_cost = [colored blue 1]; types = [instant];
    abilities { spell set_color blue; }
  }
  card @destroy_land {
    name = "Typed Land Destruction"; mana_cost = [colored black 1]; types = [sorcery];
    abilities { spell destroy_target card_type land; }
  }
  card @destroy_noncreature {
    name = "Typed Noncreature Destruction"; mana_cost = [colored white 1]; types = [instant];
    abilities { spell destroy_target card_types [artifact, enchantment]; }
  }
  card @draw {
    name = "Typed Targeted Draw"; mana_cost = [colored blue 1]; types = [instant];
    abilities { spell draw_cards 3; }
  }
  card @destroy_all_lands {
    name = "Typed Mass Land Destruction"; mana_cost = [colored white 1]; types = [sorcery];
    abilities { spell destroy_all card_type land; }
  }
  card @destroy_all_islands {
    name = "Typed Mass Island Destruction"; mana_cost = [colored green 1]; types = [sorcery];
    abilities { spell destroy_all subtype island; }
  }
  card @return_creature {
    name = "Typed Return Creature"; mana_cost = [colored blue 1]; types = [instant];
    abilities { spell move_target owner_hand card_type creature; }
  }
  card @reanimate_creature {
    name = "Typed Reanimate Creature"; mana_cost = [colored white 1]; types = [sorcery];
    abilities {
      spell move_target source_controller_battlefield from your graveyard
        card_type creature;
    }
  }
  card @static_anthem {
    name = "Typed Static Anthem"; types = [enchantment];
    abilities {
      static modify_power_toughness 1 1 where creature color white;
    }
  }
  card @unblockable_guide {
    name = "Typed Unblockable Guide"; types = [creature]; power = 1; toughness = 1;
    abilities {
      activated cant_be_blocked_until_end_of_turn target creature power_at_most 2 {
        mana_cost = [];
        taps_source = true;
      }
    }
  }
}


state {}
actions {}
"#;
    let input = parse_input(source, "typed.mtg").expect("parse typed operations");
    let pack = super::CasePackCompiler::for_named_cards(&[])
        .expect("typed-only production compiler")
        .compile_fixture(&input)
        .expect("compile typed operations");
    let pump = pack.id_for_name("Typed Pump").expect("pump definition");
    let elf = pack.id_for_name("Typed Mana Elf").expect("elf definition");
    let prism = pack
        .id_for_name("Typed Mana Prism")
        .expect("prism definition");
    let counter = pack
        .id_for_name("Typed Counter")
        .expect("counter definition");
    let blocking_pump = pack
        .id_for_name("Typed Blocking Pump")
        .expect("blocking pump definition");
    let set_color = pack
        .id_for_name("Typed Color Setter")
        .expect("color setter definition");
    let destroy_land = pack
        .id_for_name("Typed Land Destruction")
        .expect("destroy definition");
    let destroy_noncreature = pack
        .id_for_name("Typed Noncreature Destruction")
        .expect("destroy union definition");
    let draw = pack
        .id_for_name("Typed Targeted Draw")
        .expect("draw definition");
    let destroy_all_lands = pack
        .id_for_name("Typed Mass Land Destruction")
        .expect("mass destroy definition");
    let destroy_all_islands = pack
        .id_for_name("Typed Mass Island Destruction")
        .expect("mass subtype destroy definition");
    let return_creature = pack
        .id_for_name("Typed Return Creature")
        .expect("move target definition");
    let reanimate_creature = pack
        .id_for_name("Typed Reanimate Creature")
        .expect("reanimation definition");
    let unblockable_guide = pack
        .id_for_name("Typed Unblockable Guide")
        .expect("unblockable definition");

    assert!(pack.spell_ability_definition(pump).is_some());
    assert!(matches!(
        pack.activated_ability_definitions(unblockable_guide)[0].targets[0].predicate,
        vizier_content_magic::TargetPredicate::CreaturePowerAtMost(2)
    ));
    assert!(matches!(
        pack.spell_ability_definition(blocking_pump)
            .and_then(|ability| ability.targets.first())
            .map(|target| &target.predicate),
        Some(vizier_content_magic::TargetPredicate::BlockingCreature)
    ));
    assert_typed_static_anthem(&pack);
    assert!(matches!(
        pack.spell_ability_definition(set_color)
            .and_then(|ability| ability.targets.first())
            .map(|target| &target.predicate),
        Some(vizier_content_magic::TargetPredicate::SpellOrPermanent)
    ));
    assert!(pack.spell_ability_definition(counter).is_some());
    assert!(pack.spell_ability_definition(destroy_land).is_some());
    assert!(pack.spell_ability_definition(destroy_noncreature).is_some());
    assert!(matches!(
        pack.spell_ability_definition(draw)
            .and_then(|ability| ability.targets.first())
            .map(|target| &target.predicate),
        Some(vizier_content_magic::TargetPredicate::Player)
    ));
    assert!(
        pack.spell_ability_definition(destroy_all_lands)
            .is_some_and(|ability| ability.targets.is_empty())
    );
    assert!(
        pack.spell_ability_definition(destroy_all_islands)
            .is_some_and(|ability| ability.targets.is_empty())
    );
    assert!(matches!(
        pack.spell_ability_definition(return_creature)
            .and_then(|ability| ability.targets.first())
            .map(|target| &target.predicate),
        Some(vizier_content_magic::TargetPredicate::PermanentTypes(_))
    ));
    assert!(matches!(
        pack.spell_ability_definition(reanimate_creature)
            .and_then(|ability| ability.targets.first())
            .map(|target| &target.predicate),
        Some(vizier_content_magic::TargetPredicate::SourceControllerZoneCards {
            zone: vizier_content_magic::AbilityZone::Graveyard,
            card_types,
        }) if card_types.len() == 1
    ));
    assert_eq!(pack.mana_ability_definitions(elf).len(), 1);
    assert_eq!(
        pack.mana_ability_kind_choices(prism, 0),
        [
            vizier_magic::state::ManaKind::White,
            vizier_magic::state::ManaKind::Blue,
            vizier_magic::state::ManaKind::Black,
            vizier_magic::state::ManaKind::Red,
            vizier_magic::state::ManaKind::Green,
        ]
    );
}

fn assert_typed_static_anthem(pack: &vizier_magic::CardPack) {
    let static_anthem = pack
        .id_for_name("Typed Static Anthem")
        .expect("static definition");
    let static_ability = pack
        .default_face(static_anthem)
        .and_then(|face| face.abilities.first())
        .and_then(|ability| pack.catalog().ability(*ability))
        .expect("static ability");
    assert_eq!(
        static_ability.kind,
        vizier_content_magic::AbilityKind::Static
    );
    assert_eq!(static_ability.static_contributions.len(), 1);
    assert_eq!(
        static_ability.static_contributions[0].selector.color,
        Some(vizier_content_magic::ManaColor::White)
    );
}

#[test]
fn typed_mana_spend_as_permission_lowers_without_oracle_prose() {
    crate::aura_draw_packet_tests::distinct_attack_grants_stack_and_draw_for_the_host_controller();
    crate::reach_activation_packet_tests::guide_pays_each_color_and_refuses_only_the_paid_repeat();
    crate::shadow_shroud_packet_tests::snow_cost_requires_snow_provenance();
    crate::haste_combat_packet_tests::shroud_target_boundaries();
    let source = r#"
compliance = 3;
id = "test.typed_mana_spend_as";
case = "typed mana spend-as permission";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @mana_lenses {
    name = "Typed Mana Lenses"; types = [artifact];
    abilities { static mana_spend_as white red; }
  }
}
state {}
actions {}
"#;
    let input = parse_input(source, "typed-mana-spend-as.mtg").expect("parse permission");
    let pack = compile_case_pack(&input.definitions).expect("compile permission");
    let permission = pack
        .id_for_name("Typed Mana Lenses")
        .and_then(|definition| pack.default_face(definition))
        .and_then(|face| face.abilities.first())
        .and_then(|ability| pack.catalog().ability(*ability))
        .and_then(|ability| ability.programs.continuous.first())
        .and_then(|program| pack.catalog().program(*program))
        .map(vizier_content_magic::decode_static_mana_permission)
        .transpose()
        .expect("valid static mana permission")
        .expect("static mana permission program");

    assert_eq!(
        permission,
        vizier_content_magic::StaticManaPermission::SpendAs {
            actual: vizier_content_magic::ManaKind::White,
            allowed_as: vizier_content_magic::ManaKind::Red,
        }
    );
}

#[test]
fn haste_selector_lowers_and_resolves_through_both_boundaries() {
    let source = include_str!("testdata/oracle-activated-haste-expires.mtg");
    let input = parse_input(source, "haste-selector.mtg").expect("parse haste probe");
    let ruleset = vizier_content_magic::default_ruleset().expect("ruleset");
    let probe = local_card_input(&input.definitions[0])
        .expect("probe compiler input")
        .compile(&ruleset)
        .expect("compile haste selector");
    assert!(matches!(
        probe.abilities[0].spec.effects.as_slice(),
        [vizier_content_magic::EffectSpec::Primitive(
            vizier_content_magic::EffectPrimitive::MassDamage {
                keyword: Some(vizier_content_magic::KeywordConstraint::Required(
                    vizier_content_magic::GrantedKeyword::Haste
                )),
                ..
            }
        )]
    ));

    let check = include_str!("testdata/oracle-activated-haste-expires.check");
    let mut run = crate::adapter::fixture_session_with_path();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = run(source.as_bytes(), "haste-selector.mtg", path);
        let output = String::from_utf8(result.output).unwrap();
        assert_eq!(result.code, 0, "{path:?}: {output}");
        for fact in check.lines().filter(|line| !line.is_empty()) {
            assert!(
                output.lines().any(|line| line == fact),
                "{path:?}: {output}"
            );
        }
    }
}

fn assert_composed_packet_lowering() {
    crate::tribal_anthem_packet_review_tests::parsed_permanent_compositions();
    super::spell_composed::tests::controller_draw_fixtures_match_oracle_programs();
    two_color_local_mana_matches_oracle_and_rejects_duplicate_choices();
    crate::flying_static_packet_tests::artifact_count_tracks_control_entry_departure_and_self();
    crate::flying_static_packet_tests::shinechaser_conditions_are_independent_boolean_and_live();
    crate::haste_combat_packet_tests::hydra_protection_boundaries();
    crate::haste_hexproof_packet_tests::lightning_serpent_has_power_only_counters_including_zero_x(
    );
    crate::haste_hexproof_packet_tests::elder_counts_controlled_forests_dynamically_in_all_zones();
    crate::changeling_packet_tests::mascot_pays_all_colors();
    crate::changeling_packet_tests::mascot_activation_limit_is_per_object();
    crate::changeling_packet_tests::mascot_activation_limit_resets_on_the_opponents_turn();
}
