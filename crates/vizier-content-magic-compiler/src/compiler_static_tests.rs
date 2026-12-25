#[path = "compiler_static_packet_tests.rs"]
mod packet_tests;
#[path = "compiler_static_power_toughness_tests.rs"]
mod power_toughness_tests;
use super::*;
use crate::{ReminderPolicy, RulesTextRenderer};
use vizier_content_magic::StaticOperation;
const GUARDIAN_BEAST_TEXT: &str = "As long as this creature is untapped, noncreature artifacts you control can't be enchanted, they have indestructible, and other players can't gain control of them. This effect doesn't remove Auras already attached to those artifacts.";
#[test]
fn selected_permanent_effects_compose_selector_and_independent_rules() {
    crate::compiler_triggers::aura_card_capabilities::tests::assigned_aura_trigger_cards_compile_from_oracle_text();
    crate::compiler_library_search::optional_attached::tests::optional_attached_combat_damage_search_asks_and_shuffles_only_if_accepted();
    super::attached_attack_requirement::tests::attached_pump_and_attack_requirement_compiles_and_renders();
    crate::compiler_source_counters::attached_player_damage::tests::source_counter_damage_targets_the_attached_controller_upkeep_player();
    super::attached_attack_requirement::requirement_tests::attached_attack_requirement_compiles_and_renders();
    super::attached_characteristics::attached_combat_damage_toughness::tests::attached_combat_damage_uses_toughness_compiles_and_renders();
    super::attached_enchantment_damage::tests::conditional_damage_prevention_compiles_and_renders();
    crate::compiler_attached_controller_hand_size::tests::attached_controller_hand_size_scales_and_renders_without_card_identity();
    crate::compiler_aura_characteristics::attached_pump_attack_draw::tests::attached_pump_keyword_and_attack_draw_grant_compile_and_render();
    crate::compiler_triggers::source_attack_draw::tests::source_attacks_draws_for_the_ability_controller();
    crate::compiler_triggers::attached_zone_draw::roundtrip_tests::attached_zone_draw_contracts_round_trip_and_render();
    super::attached_base_characteristics::tests::attached_artifact_base_characteristics_compile_render_and_retain_types();
    super::attached_control::tests::attached_artifact_creature_control_compiles_and_renders();
    super::attached_subtype_condition::tests::attached_human_condition_grants_trample_and_roundtrips();
    super::attached_aura_assigned_tests::assert_contracts();
    crate::compiler_aura::characteristics::color_tests::assert_packet_contract();
    crate::compiler_aura_packet_tests::assert_packet_contract();
    super::assign_as_unblocked::tests::assert_contract();
    super::blocker_power::lower_power::tests::relative_power_compiles_roundtrips_and_renders_from_ir();
    crate::compiler_countered_creatures::assert_countered_creatures_contract();
    crate::compiler_attached_characteristic_override_tests::attached_characteristic_overrides_compile_and_round_trip();
    super::attached_attack_prohibition::tests::assert_contract();
    super::attached_characteristics::tests::attached_characteristics_compile_and_round_trip();
    super::attached_combat_prohibition::tests::attached_prohibition_compiles_decodes_roundtrips_and_renders();
    crate::compiler_aura_characteristics::tests::assert_characteristics_roundtrips();
    crate::compiler_aura_characteristics::tests::kindred_aura_oracle_compiles_as_typed_characteristics();
    crate::compiler_aura_characteristics::tests::spider_man_aura_oracle_compiles_as_citizen_characteristics();
    crate::compiler_opponent_creatures_tests::opponents_creature_modifiers_compile_and_render_from_typed_selectors();
    crate::compiler_opponent_creatures_tests::your_creatures_is_not_opponents_creatures();
    crate::characteristic_count_tests::all_graveyard_card_count_compiles_decodes_and_renders();
    super::assert_intrinsic_blocker_qualification_support();
    super::blocker_count::tests::blocker_limit_compiles_roundtrips_and_renders_with_other_abilities(
    );
    super::blocker_count::tests::blocker_limit_rejects_invalid_operands();
    super::blocker_power::tests::blocker_power_thresholds_compile_decode_and_render_from_typed_ir();
    let seeker = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000a46","name":"Generic Enchant Fixture","layout":"normal","type_line":"Enchantment — Aura","mana_cost":"{2}","oracle_text":"Enchant creature\nEnchanted creature can't be blocked except by artifact creatures and/or white creatures.","keywords":["Enchant"]}"#,
        &crate::default_ruleset().unwrap(),
    ).expect("attached blocker qualification");
    let ability = &seeker.abilities[1];
    assert!(
        ability
            .static_selector
            .as_ref()
            .unwrap()
            .attached_to_source()
    );
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::BlockableOnlyByPermanentTypesOrColor {
            permanent_types: vec![PermanentType::Artifact, PermanentType::Creature],
            color: ManaColor::White,
        })
    );
    crate::compiler_static_selected::assert_selected_artifact_or_white_blocker_qualification_support();
    let guardian_source = serde_json::json!({
        "oracle_id": "34c3aebe-a224-426a-ae06-f3145193313e",
        "name": "Guardian Beast", "layout": "normal", "mana_cost": "{3}{B}",
        "type_line": "Creature — Beast", "oracle_text": GUARDIAN_BEAST_TEXT,
        "power": "2", "toughness": "4",
    });
    let guardian_source: crate::CardSource = serde_json::from_value(guardian_source).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, guardian) = grammar.compile_with_path(&guardian_source, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{guardian:?}");
    let guardian = guardian.expect("Guardian Beast");
    let ability = &guardian.abilities[0];
    let selector = ability.static_selector.as_ref().unwrap();
    assert_eq!(selector.permanent_types, [PermanentType::Artifact]);
    assert_eq!(selector.excluded_permanent_types, [PermanentType::Creature]);
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(selector.source_tapped, Some(false));
    assert_eq!(
        crate::decode_static_operations(&ability.program).unwrap(),
        vec![
            StaticOperation::AuraAttachmentRestriction {
                source_attachment_exempt: false,
                preserve_existing: true,
            },
            StaticOperation::ControllerChangeToOtherPlayerRestriction,
            StaticOperation::GrantSelectedKeyword(GrantedKeyword::Indestructible),
        ]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&guardian)).unwrap();
    let catalog = crate::build_catalog(vec![guardian], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    power_toughness_tests::assert_all_subtype_static_power_toughness_buffs_select_every_matching_creature();
    crate::compiler_static_other_subtype_power_toughness::assert_test_contract();
    global_land_animation_keeps_land_type_on_node();
    attached_compound_characteristics_compile_and_render_without_card_identity();

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000613","name":"Any Mana Replacer","layout":"normal","mana_cost":"{2}{B}","type_line":"Enchantment","oracle_text":"If a land is tapped for mana, it produces {B} instead of any other type."}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(source, &ruleset).expect("land mana replacement");
    assert_eq!(
        compiled.abilities[0]
            .static_selector
            .as_ref()
            .unwrap()
            .permanent_types,
        [PermanentType::Land]
    );
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[0].program),
        Ok(StaticOperation::LandManaProduction(crate::ManaKind::Black))
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked mana replacement ruleset");
    let catalog =
        crate::build_catalog(vec![compiled.clone()], &linked).expect("mana replacement catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered
            .plain_text(&catalog)
            .expect("mana replacement text"),
        "If a land is tapped for mana, it produces {B} instead of any other type."
    );
}

fn global_land_animation_keeps_land_type_on_node() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000612","name":"Generic Living Plane","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"World Enchantment","oracle_text":"All lands are 1/1 creatures that are still lands."}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("land animation");
    let ability = &compiled.abilities[0];
    let selector = ability.static_selector.as_ref().expect("land selector");
    assert_eq!(selector.permanent_types, [PermanentType::Land]);
    assert!(selector.subtypes.is_empty());
    assert_eq!(selector.object_relation, crate::StaticObjectRelation::Any);
    let effects = [
        crate::StaticPermanentEffect::ChangeCardTypes {
            card_types: vec![PermanentType::Creature],
            subtype: None,
            type_change: crate::CardTypeChangeMode::RetainExisting,
        },
        crate::StaticPermanentEffect::SetBasePowerToughness {
            power: 1,
            toughness: 1,
        },
    ];
    assert_eq!(
        ability.program,
        crate::compiler_static_selected::static_selected_permanent_effects_program(&effects)
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        report.plain_text(&catalog).expect("land animation text"),
        "All lands are 1/1 creatures that are still lands."
    );
}

fn halls_of_mist_last_turn_restriction_uses_node_program() {
    let source = r#"{"oracle_id":"57d7deaf-ee08-49ab-b239-1c77a1f65225","name":"Halls of Mist","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"Cumulative upkeep {1} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nCreatures that attacked during their controller's last turn can't attack.","keywords":["Cumulative upkeep"]}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Halls of Mist");
    assert!(compiled.abilities.iter().any(|ability| ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::EmitRestriction { kind: vizier_rules::RestrictionKind::CantAttackIfAttackedDuringControllersLastTurn, inputs } if inputs.is_empty()
    ))));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let face = catalog.face(catalog.cards[0].default_face).expect("face");
    let ability = catalog
        .ability(*face.abilities.last().expect("last-turn ability"))
        .expect("last-turn definition");
    let selector = &ability.static_contributions[0].selector;
    assert_eq!(
        selector.permanent_types,
        [catalog
            .registries
            .card_types
            .id_for("Creature")
            .expect("creature type")]
    );
    assert_eq!(selector.controller, StaticControllerScope::Any);
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        report.plain_text(&catalog).expect("Halls text"),
        "Cumulative upkeep {1}\nCreatures that attacked during their controller's last turn can't attack."
    );
}

#[test]
fn untapped_source_modifier_compiles_without_card_identity() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000301","name":"Generic Shelled Beast","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Turtle","oracle_text":"This creature gets +0/+3 as long as it's untapped.","power":"2","toughness":"4"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("untapped source modifier");

    let ability = &compiled.abilities[0];
    let selector = ability.static_selector.as_ref().expect("typed selector");
    assert_eq!(
        selector.object_relation,
        crate::StaticObjectRelation::Source
    );
    assert_eq!(selector.tapped, Some(false));
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::ModifyPowerToughness {
            power: 0,
            toughness: 3,
            keyword: None
        })
    );
    assert_goblin_shrine_compiles_attached_basic_land_condition_and_subtype();
}

fn assert_goblin_shrine_compiles_attached_basic_land_condition_and_subtype() {
    let source = r#"{"oracle_id":"5e35df8a-2404-4b3b-888a-25d663bd4383","name":"Goblin Shrine","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nAs long as enchanted land is a basic Mountain, Goblin creatures get +1/+0."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("Goblin Shrine static ability");
    let ability = &compiled.abilities[1];
    let condition = ability.static_condition.as_ref().expect("shrine condition");
    let selector = ability.static_selector.as_ref().expect("shrine selector");
    assert_eq!(
        *condition,
        crate::EffectCondition::AttachedObjectIsBasicLand(BasicLandType::Mountain)
    );
    assert_eq!(selector.subtypes, ["Goblin"]);
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::ModifyPowerToughness {
            power: 1,
            toughness: 0,
            keyword: None
        })
    );
}

#[test]
fn attacking_creature_buffs_compose_scope_and_signed_values() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000182","name":"Generic Battle Stones","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"Attacking creatures get +1/+0.\nAttacking creatures get -1/-0."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("global attacking-creature modifiers");

    assert_eq!(compiled.abilities.len(), 2);
    for (ability, expected_power) in compiled.abilities.iter().zip([1, -1]) {
        crate::default_ruleset()
            .unwrap()
            .verify(&ability.program)
            .unwrap();
        let selector = ability
            .static_selector
            .as_ref()
            .expect("attacking selector");
        assert_eq!(selector.controller, StaticControllerScope::Any);
        assert!(selector.attacking);
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(StaticOperation::ModifyPowerToughness {
                power: expected_power,
                toughness: 0,
                keyword: None,
            })
        );
    }
}

#[test]
fn blocker_type_and_landwalk_subtype_compile_without_card_identity() {
    crate::compiler_static_flying_only::tests::flying_only_compiles_decodes_and_renders();
    crate::compiler_static_flying_only::tests::class_decoder_requires_one_unmodified_battlefield_restriction();
    crate::compiler_static::cant_be_blocked_tests::assert_intrinsic_cant_be_blocked_compiles_and_renders();
    crate::compiler_static::cant_be_blocked_tests::assert_wall_only_restriction_is_not_intrinsic_unblockable();
    packet_tests::assert_flying_and_intrinsic_combat_restrictions_compile_and_render_together();
    crate::compiler_static::assert_supertype_landwalk_contract();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000262","name":"Generic Nomad","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Human Nomad","oracle_text":"Desertwalk\nThis creature can't be blocked by artifact creatures.","power":"2","toughness":"2","keywords":["Landwalk","Desertwalk"]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("generic combat restrictions");

    assert_eq!(compiled.abilities.len(), 2);
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(crate::StaticRestriction::LandwalkSubtype {
            subtype: "Desert".to_owned(),
        })
    );
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[1].program),
        Ok(crate::StaticRestriction::CantBeBlockedByPermanentTypes {
            permanent_types: vec![PermanentType::Artifact, PermanentType::Creature],
        })
    );
    let staff_text = "Creatures with landwalk abilities can be blocked as though they didn't have those abilities.";
    let staff_source = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000264",
        "name": "Generic Staff",
        "layout": "normal",
        "type_line": "Artifact",
        "oracle_text": staff_text,
    })
    .to_string();
    let staff =
        crate::compile_oracle_fixture(&staff_source, &ruleset).expect("global landwalk exception");
    assert_eq!(staff.abilities.len(), 1);
    assert_eq!(
        crate::decode_static_restriction(&staff.abilities[0].program),
        Ok(crate::StaticRestriction::LandwalkDoesNotApply)
    );
    // The global exception is its own restriction, not a landwalk grant that
    // happens to name no land type.
    assert_ne!(
        crate::decode_static_restriction(&staff.abilities[0].program),
        Ok(crate::StaticRestriction::LandwalkSubtype {
            subtype: String::new()
        })
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&staff))
        .expect("linked landwalk ruleset");
    let catalog = crate::build_catalog(vec![staff], &linked).expect("landwalk catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    let text = rendered.plain_text(&catalog).expect("landwalk rules text");
    assert_eq!(text, staff_text);
    for land_type in crate::BasicLandType::ALL {
        let article = if land_type == crate::BasicLandType::Island {
            "an"
        } else {
            "a"
        };
        let clause = format!(
            "This creature can't attack unless defending player controls {article} {}.",
            land_type.oracle_name()
        );
        let card = crate::compiler_activated_tests::compile_activation_fixture(&clause, "Creature");
        assert_eq!(
            crate::decode_static_restriction(&card.abilities[0].program),
            Ok(crate::StaticRestriction::CantAttackUnlessDefenderControlsBasicLand { land_type })
        );
    }

    let hipparion = crate::compile_oracle_fixture(
        r#"{"oracle_id":"306fd9d2-5ded-4857-90f4-e62d73c6aed2","name":"Hipparion","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Horse","oracle_text":"This creature can't block creatures with power 3 or greater unless you pay {1}.","power":"1","toughness":"3"}"#,
        &ruleset,
    )
    .expect("Hipparion restriction");
    assert_eq!(
        crate::decode_static_restriction(&hipparion.abilities[0].program),
        Ok(
            crate::StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid {
                minimum_power: 3,
                generic_cost: 1,
            }
        )
    );

    let conscripts = crate::compile_oracle_fixture(
        r#"{"oracle_id":"d99e1d08-32ca-49c5-97cc-e064d661202f","name":"Orcish Conscripts","layout":"normal","mana_cost":"{R}","type_line":"Creature — Orc","oracle_text":"This creature can't attack unless at least two other creatures attack.\nThis creature can't block unless at least two other creatures block.","power":"2","toughness":"2"}"#,
        &ruleset,
    )
    .expect("Orcish Conscripts restrictions");
    assert_eq!(
        crate::decode_static_restriction(&conscripts.abilities[0].program),
        Ok(crate::StaticRestriction::CantAttackUnlessOtherCreaturesAttack { minimum: 2 })
    );
    assert_eq!(
        crate::decode_static_restriction(&conscripts.abilities[1].program),
        Ok(crate::StaticRestriction::CantBlockUnlessOtherCreaturesBlock { minimum: 2 })
    );
    crate::compiler_static_lord_support::assert_tribal_lord_compiles(
        "00000000-0000-4000-8000-000000000611",
        "Generic Elf Lord",
        "Creature — Elf",
        "Other Elf creatures get +1/+1 and have forestwalk. (They can't be blocked as long as defending player controls a Forest.)",
        "Elf",
        crate::GrantedKeyword::Forestwalk,
    );
    crate::compiler_static_lord_support::assert_tribal_lord_compiles(
        "00000000-0000-4000-8000-000000000612",
        "Generic Soldier Lord",
        "Creature — Human Soldier",
        "Other Soldier creatures get +1/+1 and have first strike. (They deal combat damage before creatures without first strike.)",
        "Soldier",
        crate::GrantedKeyword::FirstStrike,
    );
    crate::compiler_static_lord_support::assert_tribal_lord_compiles(
        "00000000-0000-4000-8000-000000000615",
        "Generic Goblin Lord",
        "Creature — Goblin",
        "Other Goblins get +1/+1 and have mountainwalk.",
        "Goblin",
        crate::GrantedKeyword::Mountainwalk,
    );
    assert_source_attack_as_haste_respects_entry_turn();
    crate::compiler_static_other_controlled_subtype_support::assert_controlled_subtype_lords_render_canonical_oracle();
}

fn assert_source_attack_as_haste_respects_entry_turn() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000613","name":"Generic Fresh Attacker","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Human","oracle_text":"This creature can attack as though it had haste unless it entered this turn.","power":"3","toughness":"3"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("source attack permission");
    assert_eq!(
        compiled.abilities[0]
            .static_selector
            .as_ref()
            .unwrap()
            .object_relation,
        crate::StaticObjectRelation::Source,
    );
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[0].program),
        Ok(StaticOperation::CanAttackAsThoughHasteUnlessEnteredThisTurn)
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("source attack ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("source attack catalog");
    let text = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("source attack rules text");
    assert_eq!(
        text,
        "This creature can attack as though it had haste unless it entered this turn."
    );

    let wall_source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000614","name":"Any Wallbound Insect","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Insect","oracle_text":"This creature can't be blocked by non-Wall creatures.","power":"2","toughness":"2"}"#;
    let wallbound =
        crate::compile_oracle_fixture(wall_source, &crate::default_ruleset().expect("ruleset"))
            .expect("Wall-only blocking");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&wallbound))
        .expect("linked Wall restriction ruleset");
    let catalog = crate::build_catalog(vec![wallbound], &linked).expect("Wall restriction catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered
            .plain_text(&catalog)
            .expect("Wall restriction text"),
        "This creature can't be blocked by non-Wall creatures."
    );
}

#[test]
fn attached_block_damage_and_target_restrictions_compose_independently() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000507","name":"Generic Artifact Ward","layout":"normal","mana_cost":"{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature can't be blocked by artifact creatures.\nPrevent all damage that would be dealt to enchanted creature by artifact sources.\nEnchanted creature can't be the target of abilities from artifact sources.","colors":["W"],"keywords":["Enchant"]}"#;
    let compiled = crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
        .expect("independent attached restrictions");

    assert_eq!(compiled.abilities.len(), 4);
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[2].program),
        Ok(crate::StaticRestriction::DamageInterception {
            source: crate::StaticDamageSource::PermanentTypes(vec![PermanentType::Artifact]),
            recipient: crate::StaticDamageRecipient::AttachedObject,
            condition: crate::StaticDamageCondition::Always,
            outcome: crate::StaticDamageOutcome::Prevent,
        })
    );
    assert!(
        compiled.abilities[3]
            .static_selector
            .as_ref()
            .is_some_and(crate::StaticPermanentSelector::attached_to_source)
    );
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[1].program),
        Ok(crate::StaticOperation::CantBeBlockedByPermanentTypes {
            permanent_types: vec![PermanentType::Artifact, PermanentType::Creature],
        })
    );
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[3].program),
        Ok(crate::StaticOperation::CantBeTargetedByPermanentTypes {
            origin: crate::StaticTargetingOrigin::Ability,
            permanent_types: vec![PermanentType::Artifact],
        })
    );
    let ruleset = crate::default_ruleset().expect("ruleset");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("attached restrictions ruleset");
    let catalog =
        crate::build_catalog(vec![compiled], &linked).expect("attached restrictions catalog");
    let face = catalog.face(catalog.cards[0].default_face).expect("face");
    let block = catalog
        .ability(face.abilities[1])
        .expect("blocking restriction");
    assert_eq!(
        block.static_contributions[0].selector.object_relation,
        crate::StaticObjectRelation::AttachedToSource
    );
    crate::compiler_cost_modifier_targeted_tests::assert_targeted_activation_cost_reduction_compiles_from_oracle_text();
    crate::compiler_cost_modifier_targeted_tests::assert_equip_keyword_compiles_to_a_sorcery_targeted_attachment_action();
    crate::compiler_reconfigure::tests::costs_lower_to_two_sorcery_abilities_and_roundtrip();
    crate::compiler_triggers::assert_equipment_entry_attachment_compiles_and_renders();
}

fn attached_compound_characteristics_compile_and_render_without_card_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let sources = [
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000613","name":"Generic Errantry","layout":"normal","mana_cost":"{1}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +3/+0 and can only attack alone.","colors":["R"],"keywords":["Enchant"]}"#,
            vec![
                StaticOperation::ModifyPowerToughness {
                    power: 3,
                    toughness: 0,
                    keyword: None,
                },
                StaticOperation::AttacksAlone,
            ],
            true,
            "Enchant creature\nEnchanted creature gets +3/+0 and can only attack alone.",
        ),
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000614","name":"Generic Wings","layout":"normal","mana_cost":"{W}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+0 and has flying and first strike.","colors":["W","U"],"keywords":["Enchant"]}"#,
            vec![
                StaticOperation::ModifyPowerToughness {
                    power: 1,
                    toughness: 0,
                    keyword: None,
                },
                StaticOperation::GrantSelectedKeyword(GrantedKeyword::Flying),
                StaticOperation::GrantSelectedKeyword(GrantedKeyword::FirstStrike),
            ],
            false,
            "Enchant creature\nEnchanted creature gets +1/+0 and has flying and first strike.",
        ),
    ];
    for (source, expected_operations, attack_alone, expected_text) in sources {
        let compiled = crate::compile_json_line(source, &ruleset).expect("compound Aura");
        // The parts of a printed ability share its position.
        let parts = compiled
            .abilities
            .iter()
            .filter(|ability| ability.ordinal == 1)
            .map(|ability| {
                ruleset.verify(&ability.program).unwrap();
                crate::decode_static_operations(&ability.program).unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(parts.concat(), expected_operations);
        let ability = compiled.abilities.last().expect("Aura ability");
        assert_eq!(
            ability.program.operations.iter().any(|operation| matches!(
                operation,
                vizier_rules::Operation::EmitRestriction {
                    kind: vizier_rules::RestrictionKind::AttacksAlone,
                    inputs,
                } if inputs.is_empty()
            )),
            attack_alone
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("compound Aura ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("compound Aura catalog");
        let face = catalog
            .face(catalog.cards[0].default_face)
            .expect("Aura face");
        let ability = catalog
            .ability(*face.abilities.last().expect("compound Aura ability"))
            .expect("compound Aura definition");
        assert!(ability.static_contributions.iter().any(|contribution| {
            contribution.selector.object_relation == crate::StaticObjectRelation::AttachedToSource
        }));
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert_eq!(
            report.plain_text(&catalog).expect("compound Aura text"),
            expected_text
        );
    }
}

#[test]
fn source_buff_while_controller_controls_basic_land_compiles_generically() {
    crate::compiler_permanent_condition_tests::assert_conditional_modifier_word_order_round_trips_without_card_identity();
    crate::compiler_static_turn_keyword::tests::turn_keyword_compiles_lowers_roundtrips_and_renders(
    );
    crate::compiler_static_turn_keyword::jump_tests::jump_and_equipment_mana_compile_roundtrip_and_render();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000011b","name":"Any Conditional Troll","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Troll","oracle_text":"This creature gets +1/+1 as long as you control a Swamp.\n{B}: Regenerate this creature.","power":"2","toughness":"2"}"#;
    let compiled = crate::compile_json_line(source, &ruleset).expect("conditional source buff");
    assert_eq!(compiled.abilities.len(), 2);
    let selector = compiled.abilities[0]
        .static_condition
        .as_ref()
        .unwrap()
        .object_set()
        .expect("permanent-set condition");
    assert_eq!(selector.required_subtypes, ["Swamp"]);
    assert_eq!(
        selector.controller,
        Some(crate::EffectRecipient::AbilityController)
    );
    assert_eq!(
        compiled.abilities[0]
            .static_selector
            .as_ref()
            .unwrap()
            .object_relation,
        crate::StaticObjectRelation::Source
    );
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[0].program),
        Ok(crate::StaticOperation::ModifyPowerToughness {
            power: 1,
            toughness: 1,
            keyword: None,
        })
    );
    assert!(
        !compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::NativeCall { .. } | Operation::CompareInt { .. }
            ))
    );
    let water = crate::compile_oracle_fixture(
        r#"{"oracle_id":"cfa373c4-6e42-4cf3-94a4-841f2824603e","name":"Water Wurm","layout":"normal","mana_cost":"{U}","type_line":"Creature — Wurm","oracle_text":"This creature gets +0/+1 as long as an opponent controls an Island.","power":"1","toughness":"1"}"#,
        &ruleset,
    )
    .expect("opponent basic-land conditional");
    let selector = water.abilities[0]
        .static_condition
        .as_ref()
        .unwrap()
        .object_set()
        .unwrap();
    assert_eq!(
        selector.controller,
        Some(crate::EffectRecipient::TargetController)
    );
    // "An Island" supplies a subtype. A card type is a separate filter.
    assert!(selector.permanent_types.is_empty());
    assert_eq!(selector.required_subtypes, ["Island"]);
    assert_eq!(
        crate::decode_static_operation(&water.abilities[0].program),
        Ok(StaticOperation::ModifyPowerToughness {
            power: 0,
            toughness: 1,
            keyword: None
        })
    );
    let goblin_caves = crate::compile_oracle_fixture(
        r#"{"oracle_id":"3ab5c3a7-12e7-4394-a495-0bc7c310bf9c","name":"Goblin Caves","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nAs long as enchanted land is a basic Mountain, Goblin creatures get +0/+2.","keywords":["Enchant"]}"#,
        &ruleset,
    )
    .expect("attached basic-land conditional");
    let ability = &goblin_caves.abilities[1];
    assert_eq!(
        ability.static_condition,
        Some(crate::EffectCondition::AttachedObjectIsBasicLand(
            BasicLandType::Mountain
        ))
    );
    assert_eq!(
        ability.static_selector.as_ref().unwrap().subtypes,
        ["Goblin"]
    );
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::ModifyPowerToughness {
            power: 0,
            toughness: 2,
            keyword: None
        })
    );
    crate::compiler_metalcraft_tests::compiles_and_renders_generic_oracle_stat_and_keyword_grants();
    crate::compiler_metalcraft_tests::compiles_and_renders_trailing_metalcraft_condition_for_controlled_creatures();
    crate::compiler_permanent_condition_tests::assert_opponent_nontoken_condition_round_trips();
    crate::compiler_permanent_condition_tests::compiles_equipment_gate();
    crate::compiler_threshold::tests::assert_threshold_effects_are_typed_and_render_from_their_condition();
    crate::compiler_descend::tests::descend_static_variants_compile_render_and_round_trip();
    crate::compiler_delirium_tests::delirium_compiles_and_renders_from_oracle_without_intrinsic_keyword();
    assert_conditional_banding_compiles(&ruleset);
    assert_controlled_subtype_banding_renders_canonical_oracle(&ruleset);
    turn_scoped_static_modifiers_compile_and_render_without_card_identity();
}

fn assert_controlled_subtype_banding_renders_canonical_oracle(ruleset: &vizier_rules::Ruleset) {
    let oracle = "Wall creatures you control get +1/+0 and have banding. (Any creatures with banding, and up to one without, can attack in a band. Bands are blocked as a group. If any creatures with banding you control are blocking or being blocked by a creature, you divide that creature's combat damage, not its controller, among any of the creatures it's being blocked by or is blocking.)";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000120",
        "name": "Generic Fortification",
        "layout": "normal",
        "mana_cost": "{1}{W}{W}",
        "type_line": "Enchantment",
        "oracle_text": oracle,
    })
    .to_string();
    let node = crate::compile_json_line(&source, ruleset).expect("controlled Wall banding");
    let ability = &node.abilities[0];
    assert!(ability.keywords.contains(&crate::GrantedKeyword::Banding));
    let selector = ability.static_selector.as_ref().expect("Wall selector");
    assert_eq!(selector.subtypes, ["Wall"]);
    assert_eq!(
        selector.controller,
        crate::StaticControllerScope::SourceController
    );
    let compiled = node;
    let linked = crate::ruleset_for_cards(ruleset, std::slice::from_ref(&compiled))
        .expect("controlled Wall banding ruleset");
    let catalog =
        crate::build_catalog(vec![compiled], &linked).expect("controlled Wall banding catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        report
            .plain_text(&catalog)
            .expect("controlled Wall banding text"),
        "Wall creatures you control get +1/+0 and have banding."
    );
}

fn turn_scoped_static_modifiers_compile_and_render_without_card_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000011f","name":"Generic Vibrating Sphere","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"During your turn, creatures you control get +2/+0.\nDuring turns other than yours, creatures you control get -0/-2."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("turn-scoped modifiers");

    assert_eq!(compiled.abilities.len(), 2);
    for (ability, condition, power, toughness) in [
        (
            &compiled.abilities[0],
            crate::EffectCondition::SourceControllerIsActivePlayer,
            2,
            0,
        ),
        (
            &compiled.abilities[1],
            crate::EffectCondition::Not(Box::new(
                crate::EffectCondition::SourceControllerIsActivePlayer,
            )),
            0,
            -2,
        ),
    ] {
        assert_eq!(ability.static_condition.as_ref(), Some(&condition));
        let selector = ability.static_selector.as_ref().unwrap();
        assert_eq!(selector.controller, StaticControllerScope::SourceController);
        assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(StaticOperation::ModifyPowerToughness {
                power,
                toughness,
                keyword: None
            })
        );
    }

    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("turn-scoped ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("turn-scoped catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        report.plain_text(&catalog).expect("turn-scoped rules text"),
        "During your turn, creatures you control get +2/+0.\nDuring turns other than yours, creatures you control get -0/-2."
    );
}

fn assert_conditional_banding_compiles(ruleset: &vizier_rules::Ruleset) {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000011e","name":"Any Conditional Bander","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Wolf","oracle_text":"This creature has banding as long as you control a Plains.","power":"2","toughness":"2"}"#;
    let compiled = crate::compile_oracle_fixture(source, ruleset).expect("conditional banding");

    let ability = &compiled.abilities[0];
    assert_eq!(
        ability.static_selector.as_ref().unwrap().object_relation,
        crate::StaticObjectRelation::Source
    );
    let selector = ability
        .static_condition
        .as_ref()
        .unwrap()
        .object_set()
        .expect("permanent-set condition");
    assert_eq!(selector.required_subtypes, ["Plains"]);
    assert_eq!(
        selector.controller,
        Some(crate::EffectRecipient::AbilityController)
    );
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[0].program),
        Ok(crate::StaticOperation::ModifyPowerToughness {
            power: 0,
            toughness: 0,
            keyword: Some(crate::GrantedKeyword::Banding),
        })
    );
}

#[test]
fn players_skip_untap_steps_compiles_without_card_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000011a","name":"Any Stasis","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment","oracle_text":"Players skip their untap steps.\nAt the beginning of your upkeep, sacrifice this enchantment unless you pay {U}."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("skip-untap restriction");

    assert_eq!(compiled.abilities.len(), 2);
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(crate::StaticRestriction::PlayersSkipUntapSteps)
    );
    let ability = &compiled.abilities[1];
    let trigger = ability.spec.trigger.as_ref().expect("upkeep trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::StepOrPhase);
    let payment = ability
        .spec
        .resolution_payment
        .as_ref()
        .or(trigger.resolution_payment.as_ref())
        .expect("upkeep payment");
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert!(
        matches!(&payment.cost, crate::ResolutionPaymentCostSpec::Fixed(cost) if cost.symbols == [crate::ManaSymbol::Kind(crate::ManaKind::Blue)])
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::SacrificeObject,
            ..
        }
    )));
    ruleset.verify(&ability.program).unwrap();
}

#[test]
fn optional_source_untap_compiles_without_card_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (oracle_id, name, permanent) in [
        (
            "00000000-0000-4000-8000-00000000011c",
            "Generic Optional Artifact",
            "artifact",
        ),
        (
            "00000000-0000-4000-8000-00000000011d",
            "Generic Optional Creature",
            "creature",
        ),
        (
            "00000000-0000-0000-0000-00000000011e",
            "Generic Optional Land",
            "land",
        ),
    ] {
        let type_line = if permanent == "artifact" {
            "Artifact"
        } else if permanent == "creature" {
            "Creature"
        } else {
            "Land"
        };
        let source = format!(
            r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{2}}","type_line":"{type_line}","oracle_text":"You may choose not to untap this {permanent} during your untap step.","power":"2","toughness":"2"}}"#,
        );
        let compiled =
            crate::compile_oracle_fixture(&source, &ruleset).expect("optional source untap");

        assert_eq!(
            crate::decode_static_restriction(&compiled.abilities[0].program),
            Ok(crate::StaticRestriction::MayChooseNotToUntapSource)
        );
    }
    assert_counter_condition_keeps_the_plain_source_prohibition_distinct();
}

/// A counter-conditioned prohibition carries its condition in the program, so
/// it must stay distinguishable from the prohibition that always applies.
fn assert_counter_condition_keeps_the_plain_source_prohibition_distinct() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (oracle_id, type_line, clause, expected) in [
        (
            "00000000-0000-4000-8000-00000000011f",
            "Land",
            "This land doesn't untap during your untap step if it has a depletion counter on it.",
            crate::UntapRestrictionSubject::SourceIfCounter {
                counter: crate::CounterKind::Depletion,
            },
        ),
        (
            "00000000-0000-4000-8000-000000000120",
            "Artifact",
            "This artifact doesn't untap during your untap step.",
            crate::UntapRestrictionSubject::Source,
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"{oracle_id}","name":"Generic Stopped Permanent {oracle_id}","layout":"normal","mana_cost":"","type_line":"{type_line}","oracle_text":"{clause}"}}"#,
        );
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("untap prohibition");
        assert_eq!(
            crate::decode_static_restriction(&compiled.abilities[0].program),
            Ok(
                crate::StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                    subject: expected,
                }
            ),
            "{clause}"
        );
    }
}

#[test]
fn static_cost_increases_compile_without_card_identity() {
    crate::compiler_morph_cost_tests::morph_cost_increase_compiles_decodes_and_renders();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000011b","name":"Any Gloom","layout":"normal","mana_cost":"{2}{B}","type_line":"Enchantment","oracle_text":"White spells cost {3} more to cast.\nActivated abilities of white enchantments cost {3} more to activate."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("static cost increases");

    assert_eq!(compiled.abilities.len(), 2);
    assert_eq!(
        crate::decode_static_cost_modifier(&compiled.abilities[0].program),
        Ok(crate::StaticCostModifier::Spell {
            color: ManaColor::White,
            generic: 3,
        })
    );
    assert_eq!(
        crate::decode_static_cost_modifier(&compiled.abilities[1].program),
        Ok(crate::StaticCostModifier::ActivatedAbility {
            selector: crate::StaticActivatedAbilitySelector {
                color: Some(ManaColor::White),
                permanent_type: PermanentType::Enchantment,
                object_relation: crate::StaticObjectRelation::Any,
                target_relation: crate::StaticActivatedAbilityTargetRelation::Any,
                ability_filter: crate::StaticActivatedAbilityFilter::Any,
            },
            modification: crate::StaticGenericCostModification::Increase(3),
        })
    );
    let drought_source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000011d","name":"Drought","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, sacrifice this enchantment unless you pay {W}{W}.\nSpells cost an additional \"Sacrifice a Swamp\" to cast for each black mana symbol in their mana costs.\nActivated abilities cost an additional \"Sacrifice a Swamp\" to activate for each black mana symbol in their activation costs.","colors":["W"]}"#;
    let drought = crate::compile_oracle_fixture(drought_source, &ruleset).expect("Drought");
    assert_eq!(drought.abilities.len(), 3);
    assert_eq!(
        crate::decode_static_cost_modifier(&drought.abilities[1].program),
        Ok(crate::StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol)
    );
    assert_eq!(
        crate::decode_static_cost_modifier(&drought.abilities[2].program),
        Ok(crate::StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol)
    );
    assert_drk_static_consumers_compile_through_typed_owners(&ruleset);
}

fn assert_drk_static_consumers_compile_through_typed_owners(ruleset: &vizier_rules::Ruleset) {
    use crate::{CharacteristicCount, CharacteristicExpression as Expr};

    let stone = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000701","name":"Stone Calendar","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"Spells you cast cost {1} less to cast."}"#,
        ruleset,
    )
    .expect("Stone Calendar");
    assert_eq!(
        crate::decode_static_cost_modifier(&stone.abilities[0].program),
        Ok(crate::StaticCostModifier::SpellReduction { generic: 1 })
    );

    let moon = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000702","name":"Blood Moon","layout":"normal","mana_cost":"{2}{R}","type_line":"Enchantment","oracle_text":"Nonbasic lands are Mountains."}"#,
        ruleset,
    )
    .expect("Blood Moon");
    assert_eq!(
        moon.abilities[0].program,
        crate::compiler_static::static_set_nonbasic_land_type_program(BasicLandType::Mountain)
    );
    let linked =
        crate::ruleset_for_cards(ruleset, std::slice::from_ref(&moon)).expect("Blood Moon ruleset");
    let catalog = crate::build_catalog(vec![moon], &linked).expect("Blood Moon catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid Blood Moon catalog");

    let path = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000703","name":"Hidden Path","layout":"normal","mana_cost":"{2}{G}","type_line":"Enchantment","oracle_text":"Green creatures have forestwalk."}"#,
        ruleset,
    )
    .expect("Hidden Path");
    let ability = &path.abilities[0];
    assert_eq!(
        ability.static_selector.as_ref().unwrap().color,
        Some(ManaColor::Green)
    );
    assert!(ability.keywords.contains(&GrantedKeyword::Forestwalk));
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::ModifyPowerToughness {
            power: 0,
            toughness: 0,
            keyword: Some(GrantedKeyword::Forestwalk)
        })
    );

    let angry = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000704","name":"Angry Mob","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Creature","oracle_text":"Trample\nDuring your turn, Angry Mob's power and toughness are each equal to 2 plus the number of Swamps your opponents control. During turns other than yours, Angry Mob's power and toughness are each 2.","power":"2+*","toughness":"2+*","keywords":["Trample"]}"#,
        ruleset,
    )
    .expect("Angry Mob");
    assert_eq!(angry.abilities.len(), 2);
    let active = crate::EffectCondition::SourceControllerIsActivePlayer;
    let active_stats = Expr::Add(
        Box::new(Expr::Constant(2)),
        Box::new(Expr::Count(CharacteristicCount::OpponentsSwamps)),
    );
    for (ability, condition, value) in [
        (&angry.abilities[0], active.clone(), active_stats),
        (
            &angry.abilities[1],
            crate::EffectCondition::Not(Box::new(active)),
            Expr::Constant(2),
        ),
    ] {
        assert_eq!(ability.spec.active_zones, [crate::AbilityZone::Any]);
        assert_eq!(ability.static_condition.as_ref(), Some(&condition));
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(StaticOperation::DefinePowerToughness {
                power: Some(value.clone()),
                toughness: Some(value),
            })
        );
    }

    let sources = [
        (
            "Stone Calendar",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000701","name":"Stone Calendar","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"Spells you cast cost {1} less to cast."}"#,
        ),
        (
            "Blood Moon",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000702","name":"Blood Moon","layout":"normal","mana_cost":"{2}{R}","type_line":"Enchantment","oracle_text":"Nonbasic lands are Mountains."}"#,
        ),
        (
            "Hidden Path",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000703","name":"Hidden Path","layout":"normal","mana_cost":"{2}{G}","type_line":"Enchantment","oracle_text":"Green creatures have forestwalk."}"#,
        ),
        (
            "Angry Mob",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000704","name":"Angry Mob","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Creature","oracle_text":"Trample\nDuring your turn, Angry Mob's power and toughness are each equal to 2 plus the number of Swamps your opponents control. During turns other than yours, Angry Mob's power and toughness are each 2.","power":"2+*","toughness":"2+*","keywords":["Trample"]}"#,
        ),
    ];
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (name, source) in sources {
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect(name);
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect(name);
        let loaded = crate::load_cardpack(&artifact)
            .unwrap_or_else(|error| panic!("{name} cardpack failed to load: {error:?}"));
        assert_eq!(crate::encode_cardpack(&loaded).expect(name), artifact);
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .expect(name);
        let source: crate::CardSource = serde_json::from_str(source).expect(name);
        assert_eq!(rendered, source.oracle_text.unwrap_or_default(), "{name}");
    }
}

#[test]
fn attached_activated_cost_reduction_compiles_from_typed_axes() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000011c","name":"Generic Power Aura","layout":"normal","mana_cost":"{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant artifact\nEnchanted artifact's activated abilities cost {2} less to activate. This effect can't reduce the mana in that cost to less than one mana."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("static cost reduction");

    assert_eq!(compiled.abilities.len(), 2);
    assert_eq!(
        crate::decode_static_cost_modifier(&compiled.abilities[1].program),
        Ok(crate::StaticCostModifier::ActivatedAbility {
            selector: crate::StaticActivatedAbilitySelector {
                color: None,
                permanent_type: PermanentType::Artifact,
                object_relation: crate::StaticObjectRelation::AttachedToSource,
                target_relation: crate::StaticActivatedAbilityTargetRelation::Any,
                ability_filter: crate::StaticActivatedAbilityFilter::Any,
            },
            modification: crate::StaticGenericCostModification::Reduce {
                amount: 2,
                minimum_total_mana: 1,
            },
        })
    );

    packet_tests::assert_spell_target_reduction_lowers_to_typed_modifier();
    packet_tests::assert_graveyard_activated_abilities_lower_to_typed_contribution();
}

#[test]
fn untap_maximum_compiles_without_card_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000120","name":"Any Winter Artifact","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"As long as this artifact is untapped, players can't untap more than one land during their untap steps."}"#;
    let node = crate::compile_oracle_fixture(source, &ruleset).expect("node untap limit");
    assert_eq!(node.abilities.len(), 1);
    assert_eq!(
        crate::decode_static_restriction(&node.abilities[0].program),
        Ok(crate::StaticRestriction::UntapMaximum {
            permanents: crate::UntapLimited {
                permanent_type: Some(PermanentType::Land),
                nonbasic: false,
            },
            players: crate::StaticPlayerReference::EachPlayer,
            maximum: 1,
            source_tap_condition: SourceTapCondition::Untapped,
        })
    );

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000121","name":"Any Smoke Enchantment","layout":"normal","mana_cost":"{R}{R}","type_line":"Enchantment","oracle_text":"Players can't untap more than one creature during their untap steps."}"#;
    let node = crate::compile_oracle_fixture(source, &ruleset).expect("node untap limit");
    assert_eq!(node.abilities.len(), 1);
    assert_eq!(
        crate::decode_static_restriction(&node.abilities[0].program),
        Ok(crate::StaticRestriction::UntapMaximum {
            permanents: crate::UntapLimited {
                permanent_type: Some(PermanentType::Creature),
                nonbasic: false,
            },
            players: crate::StaticPlayerReference::EachPlayer,
            maximum: 1,
            source_tap_condition: SourceTapCondition::Any,
        })
    );

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000122","name":"Any Damping Enchantment","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment","oracle_text":"Players can't untap more than one artifact during their untap steps."}"#;
    let node = crate::compile_oracle_fixture(source, &ruleset).expect("node untap limit");
    assert_eq!(node.abilities.len(), 1);
    assert_eq!(
        crate::decode_static_restriction(&node.abilities[0].program),
        Ok(crate::StaticRestriction::UntapMaximum {
            permanents: crate::UntapLimited {
                permanent_type: Some(PermanentType::Artifact),
                nonbasic: false,
            },
            players: crate::StaticPlayerReference::EachPlayer,
            maximum: 1,
            source_tap_condition: SourceTapCondition::Any,
        })
    );
}

#[test]
fn parses_color_and_controller_static_buffs() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (oracle_text, land_type, color) in [
        (
            "All Forests are 1/1 creatures that are still lands.",
            BasicLandType::Forest,
            None,
        ),
        (
            "All Swamps are 1/1 black creatures that are still lands.",
            BasicLandType::Swamp,
            Some(ManaColor::Black),
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-00000000011c","name":"Any Land Animator","layout":"normal","mana_cost":"{{2}}{{G}}","type_line":"Enchantment","oracle_text":"{oracle_text}"}}"#
        );
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("land animation");
        assert_eq!(
            compiled.abilities[0]
                .static_selector
                .as_ref()
                .unwrap()
                .subtypes,
            [land_type.oracle_name()]
        );
        let mut effects = vec![crate::StaticPermanentEffect::ChangeCardTypes {
            card_types: vec![PermanentType::Creature],
            subtype: None,
            type_change: crate::CardTypeChangeMode::RetainExisting,
        }];
        if let Some(color) = color {
            effects.push(crate::StaticPermanentEffect::SetColors(vec![color]));
        }
        effects.push(crate::StaticPermanentEffect::SetBasePowerToughness {
            power: 1,
            toughness: 1,
        });
        assert_eq!(
            compiled.abilities[0].program,
            crate::compiler_static_selected::static_selected_permanent_effects_program(&effects)
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("land animation ruleset");
        let catalog =
            crate::build_catalog(vec![compiled], &linked).expect("land animation catalog");
        vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid animation catalog");
    }
    for (text, color, controller, tapped, attacking, power, toughness) in [
        (
            "White creatures get +1/+1.",
            Some(ManaColor::White),
            StaticControllerScope::Any,
            None,
            false,
            1,
            1,
        ),
        (
            "Red creatures get +1/+1.",
            Some(ManaColor::Red),
            StaticControllerScope::Any,
            None,
            false,
            1,
            1,
        ),
        (
            "Untapped creatures you control get +0/+2.",
            None,
            StaticControllerScope::SourceController,
            Some(false),
            false,
            0,
            2,
        ),
        (
            "Attacking creatures you control get +1/+0.",
            None,
            StaticControllerScope::SourceController,
            None,
            true,
            1,
            0,
        ),
    ] {
        let card = crate::compiler_activated_tests::compile_activation_fixture(text, "Enchantment");
        let ability = &card.abilities[0];
        let selector = ability.static_selector.as_ref().unwrap();
        assert_eq!(
            (
                selector.color,
                selector.controller,
                selector.tapped,
                selector.attacking,
                selector.blocking,
                selector.object_relation
            ),
            (
                color,
                controller,
                tapped,
                attacking,
                false,
                crate::StaticObjectRelation::Any
            )
        );
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(StaticOperation::ModifyPowerToughness {
                power,
                toughness,
                keyword: None
            })
        );
    }
    let merfolk = crate::compiler_activated_tests::compile_activation_fixture(
        "Other Merfolk get +1/+1 and have islandwalk.",
        "Creature — Merfolk",
    );
    let ability = &merfolk.abilities[0];
    let selector = ability.static_selector.as_ref().expect("merfolk selector");
    assert_eq!(selector.subtypes, ["Merfolk"]);
    assert_eq!(
        selector.object_relation,
        crate::StaticObjectRelation::OtherThanSource
    );
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::ModifyPowerToughness {
            power: 1,
            toughness: 1,
            keyword: Some(GrantedKeyword::Islandwalk)
        })
    );
    for (oracle, expected) in [
        (
            "This creature can't block creatures with power 2 or greater.",
            crate::StaticRestriction::CantBlockAttackerPowerAtLeast { minimum_power: 2 },
        ),
        (
            "This creature can't block.",
            crate::StaticRestriction::CantBlock,
        ),
    ] {
        let card = crate::compiler_activated_tests::compile_activation_fixture(oracle, "Creature");
        assert_eq!(
            crate::decode_static_restriction(&card.abilities[0].program),
            Ok(expected)
        );
    }
    halls_of_mist_last_turn_restriction_uses_node_program();
    assert_brand_of_ill_omen_compiles_attached_controller_spell_restriction();
    crate::compiler_banding_tests::legendary_bands_with_other_is_typed_and_roundtrips_each_color();
    crate::compiler_banding_tests::banding_and_every_bands_with_other_form_are_removed_by_one_typed_effect();
}

#[test]
fn entry_characteristic_profiles_compile_without_card_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000173","name":"Generic Malleable Construct","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Shapeshifter","oracle_text":"As this creature enters, it becomes your choice of a 3/3 artifact creature, a 2/2 artifact creature with flying, or a 1/6 Wall artifact creature with defender in addition to its other types. (A creature with defender can't attack.)","power":"*","toughness":"*"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("entry characteristic choice");
    let choice = crate::decode_entry_characteristics(&compiled.abilities[0].program)
        .expect("valid profile program")
        .expect("profile choice");
    assert_eq!(choice.options.len(), 3);
    assert_eq!(
        (choice.options[1].power, choice.options[1].toughness),
        (2, 2)
    );
    assert_eq!(choice.options[1].keywords, vec![GrantedKeyword::Flying]);
    assert_eq!(choice.options[2].add_subtype.as_deref(), Some("Wall"));
    assert_eq!(choice.options[2].keywords, vec![GrantedKeyword::Defender]);
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[0].program),
        Ok(crate::StaticOperation::EntersChooseCharacteristics)
    );
}

include!("compiler_static_fixture_assertions.rs");

#[test]
fn source_untapped_color_anthem_compiles_and_renders_from_typed_selector() {
    let source = r#"{"oracle_id":"ded2fc21-1a69-48f8-865a-467e21b2758b","name":"Juniper Order Advocate","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Human Knight","oracle_text":"As long as this creature is untapped, green creatures you control get +1/+1.","power":"1","toughness":"2"}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("full printed Advocate");
    let ability = &card.abilities[0];
    let selector = ability
        .static_selector
        .as_ref()
        .expect("typed static selector");
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::ModifyPowerToughness {
            power: 1,
            toughness: 1,
            keyword: None
        })
    );
    assert_eq!(selector.permanent_types, [PermanentType::Creature]);
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(selector.color, Some(crate::ManaColor::Green));
    assert_eq!(selector.source_tapped, Some(false));
    assert_eq!(selector.object_relation, crate::StaticObjectRelation::Any);
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    let text = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("source-blind render");
    assert_eq!(
        text,
        "As long as this creature is untapped, green creatures you control get +1/+1."
    );
}
