use crate::*;

pub(crate) fn attached_oracle_artifacts_and_source_blind_text_round_trip() {
    granted_creature_activations_round_trip_without_rewriting_targets();
    for (name, text, mana_cost) in [
        (
            "Generic Tap Draw Aura",
            "Enchant creature an opponent controls\nWhenever enchanted creature becomes tapped, you draw a card.",
            "{U}",
        ),
        (
            "Generic Upkeep Draw Aura",
            "Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, that player draws a card.",
            "{U}",
        ),
        (
            "Generic Death Draw Aura",
            "Enchant creature\nWhen enchanted creature dies, you draw two cards.",
            "{G}",
        ),
        (
            "Generic Toughness Draw Aura",
            "Enchant creature\nWhen enchanted creature dies, you gain X life and draw X cards, where X is its toughness.",
            "{3}{G}",
        ),
        (
            "Generic Paired Return Aura",
            "Enchant creature\n{U}: Return enchanted creature and this Aura to their owners' hands.",
            "{2}{U}{U}",
        ),
        (
            "Generic Pump Return Aura",
            "Enchant creature\nEnchanted creature gets +1/+3.\n{W}: Return enchanted creature to its owner's hand.",
            "{1}{W}",
        ),
        (
            "Generic Sacrifice Pump Aura",
            "Enchant creature\nSacrifice an untapped creature: Enchanted creature gets +2/+0 until end of turn.\nSacrifice enchanted creature: Creatures you control get +2/+0 until end of turn.",
            "{1}{R}",
        ),
        (
            "Generic Sacrificing Aura",
            "Enchant creature\nEnchanted creature gets +1/+1.\nSacrifice this Aura: Enchanted creature gets +3/+3 until end of turn.",
            "{G}",
        ),
        (
            "Generic Firebreathing Aura",
            "Enchant creature\nWhen this Aura enters, draw a card.\nEnchanted creature has \"{R}: This creature gets +1/+0 until end of turn.\"",
            "{R}",
        ),
        (
            "Generic Enchantment Removal Grant",
            "Enchant creature\nEnchanted creature has \"{R}: Destroy target enchantment.\"",
            "{R}",
        ),
        (
            "Generic Library Aura",
            "Enchant creature\nEnchanted creature gets -3/-0.\n{3}{U}{U}: Put enchanted creature into its owner's library third from the top.",
            "{U}",
        ),
        (
            "Generic Fourth Position Aura",
            "Enchant creature\n{3}{U}{U}: Put enchanted creature into its owner's library fourth from the top.",
            "{U}",
        ),
        (
            "Generic Mana Aura",
            "Enchant land\nEnchanted land has \"{T}: Add two mana of any one color.\"",
            "{2}{G}",
        ),
        (
            "Generic Phasing Aura",
            "Enchant creature\n{U}{U}: Enchanted creature phases out.",
            "{U}",
        ),
        (
            "Generic Cascade Aura",
            "Enchant artifact or land\nEnchanted permanent has \"{T}: Target player adds two mana of any one color. The next spell they cast this turn has cascade.\"",
            "{3}{R}{G}",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000933",
            "name": name,
            "layout": "normal",
            "mana_cost": mana_cost,
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
        })
        .to_string();
        let ruleset = default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(&source, &ruleset)
            .unwrap_or_else(|error| panic!("{name}: {error:#?}"));
        let evidence = draft_evidence(&[card]).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence)
            .unwrap_or_else(|error| panic!("{name}: {error:#?}"));
        let loaded = load_cardpack(&artifact).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), artifact);
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{name}: {:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text, "{name}");
    }
}

pub(crate) fn assert_packet_parsing() {
    crate::compiler_triggers::attached_draw::tests::attached_draw_compiles_tap_death_and_attached_controller_upkeep();
    crate::compiler_triggers::attached_draw::tests::toughness_life_draw_program_queries_subject_and_proposes_both_effects();
    crate::compiler_damage_token_creation::tests::subject_controller_gets_one_token_per_captured_damage();
    crate::compiler_damage_token_creation::tests::ability_controller_and_damage_amount_follow_event_parameters();
    crate::compiler_triggers::attached_copy_upkeep::tests::upkeep_copy_queries_the_enchanted_creature_and_sets_base_stats();
    crate::compiler_triggers::attached_copy_upkeep::tests::endless_evil_oracle_compiles_and_renders_both_triggers();
    crate::compiler_triggers::attached_damage_tokens::tests::damage_token_aura_oracles_compile_and_render();
    crate::compiler_triggers::attached_horror_return::tests::attached_death_return_is_filtered_to_a_horror_creature();
    crate::compiler_triggers::attached_return_token::tests::nurgles_rot_oracle_compiles();
    crate::compiler_activated::tap_mana::tests::tap_only_activation_adds_the_requested_amount_of_one_chosen_color();
    crate::compiler_aura_compound::tests::enchant_artifact_or_land_compiles_as_aura_attachment_to_either_type();
    crate::compiler_granted_ability::attached::tests::enchanted_artifact_or_land_grants_the_typed_target_player_activation();
    crate::compiler_ordered_zones::attached_library::tests::shattered_ego_oracle_compiles();
    crate::compiler_phasing::attached::tests::attached_creature_phasing_compiles_to_unconditional_next_untap();
}

fn granted_creature_activations_round_trip_without_rewriting_targets() {
    for clause in [
        "{R}, {T}, Discard a card: Draw a card.",
        "{B}, {T}: Put a -1/-1 counter on target creature.",
        "{B}: This creature gets +1/+1 until end of turn.",
        "{1}{U}, {T}: Target player mills three cards.",
        "{T}: Create a 1/1 green Elf Warrior creature token.",
        "{T}: This creature deals 1 damage to any target.",
        "{T}: Destroy target enchantment.",
    ] {
        let text = format!("Enchant creature\nEnchanted creature has \"{clause}\"");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000934",
            "name": "Generic Creature Activation Aura",
            "layout": "normal",
            "mana_cost": "{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
        })
        .to_string();
        let ruleset = default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(&source, &ruleset)
            .unwrap_or_else(|error| panic!("{clause}: {error:#?}"));
        let evidence = draft_evidence(&[card]).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = load_cardpack(&artifact).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), artifact);
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{clause}: {:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).unwrap(),
            text,
            "{clause}"
        );
    }
}
