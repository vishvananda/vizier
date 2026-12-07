use crate::{
    ReminderPolicy, RulesTextRenderer, compile_oracle_fixture, default_ruleset, ruleset_for_cards,
};

fn assert_activation_limit_and_noted_mana_cards_render() {
    let ruleset = default_ruleset().expect("ruleset");
    let sources = [
        r#"{"oracle_id":"c3039d19-8c98-4953-8943-9922b6ab45ef","name":"Orcish Farmer","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Orc","oracle_text":"{T}: Target land becomes a Swamp until its controller's next untap step.","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"da4ed552-a85a-47e1-ab67-5c93a9a20048","name":"Grizzled Wolverine","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Wolverine","oracle_text":"{R}: This creature gets +2/+0 until end of turn. Activate only during the declare blockers step, only if at least one creature is blocking this creature, and only once each turn.","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"e2ad4b4d-d5fe-4a64-9b40-296c8fc8bcce","name":"Jeweled Amulet","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{1}, {T}: Put a charge counter on this artifact. Note the type of mana spent to pay this activation cost. Activate only if there are no charge counters on this artifact.\n{T}, Remove a charge counter from this artifact: Add one mana of this artifact's last noted type."}"#,
        r#"{"oracle_id":"0cf78877-bf08-413c-8ecb-8c3265ac1c4a","name":"Aegis of the Meek","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}: Target 1/1 creature gets +1/+2 until end of turn."}"#,
    ];
    let compiled = sources
        .iter()
        .map(|source| compile_oracle_fixture(source, &ruleset).expect("ICE card"))
        .collect::<Vec<_>>();
    let linked = ruleset_for_cards(&ruleset, &compiled).expect("linked rules");
    let catalog = crate::build_catalog(compiled, &linked).expect("catalog");
    let expected = [
        "{T}: Target land becomes a Swamp until its controller's next untap step.",
        "{R}: This creature gets +2/+0 until end of turn. Activate only during the declare blockers step, only if at least one creature is blocking this creature, and only once each turn.",
        "{1}, {T}: Put a charge counter on this artifact. Note the type of mana spent to pay this activation cost. Activate only if there are no charge counters on this artifact.\n{T}, Remove a charge counter from this artifact: Add one mana of this artifact's last noted type.",
        "{1}, {T}: Target 1/1 creature gets +1/+2 until end of turn.",
    ];
    for card in &catalog.cards {
        let name = catalog
            .registries
            .card_names
            .get(card.name)
            .expect("card name")
            .external_id
            .as_str();
        let expected = match name {
            "Orcish Farmer" => expected[0],
            "Grizzled Wolverine" => expected[1],
            "Jeweled Amulet" => expected[2],
            "Aegis of the Meek" => expected[3],
            _ => panic!("unexpected card {name}"),
        };
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(card.id);
        assert!(report.is_complete(), "{expected}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("plain text"), expected);
    }
}

#[test]
fn permanent_set_conditions_render_and_round_trip_without_source_prose() {
    super::rules_text_static_targeted_cost_tests::assert_targeted_activation_cost_reduction_renders_oracle_text();
    super::rules_text_static_targeted_cost_tests::assert_equip_keyword_renders_from_the_typed_action();
    assert_activation_limit_and_noted_mana_cards_render();
    colored_attack_costs_round_trip_through_the_artifact_without_source_prose();
    let ruleset = default_ruleset().expect("ruleset");
    for (type_line, oracle) in [
        (
            "Artifact Land",
            "This land enters tapped.\n{2}, Sacrifice this land: Draw a card.",
        ),
        ("Artifact Creature", "This creature enters tapped."),
        ("Artifact", "This artifact enters tapped."),
        ("Enchantment", "This enchantment enters tapped."),
        ("Enchantment", "Creatures you control have trample."),
        (
            "Enchantment",
            "As this enchantment enters, choose a color and an opponent.\nWhite creatures get +2/+1 as long as the chosen player controls a nontoken permanent of the chosen color.\nWhen the chosen player controls no nontoken permanents of the chosen color, sacrifice this enchantment.",
        ),
        (
            "Creature",
            "This creature gets +1/+2 as long as you control a Forest.",
        ),
        (
            "Creature",
            "This creature gets +2/+1 as long as you control an Island.",
        ),
        (
            "Creature",
            "This creature has banding as long as you control a Plains.",
        ),
        (
            "Creature",
            "When you control no Plains, sacrifice this creature.",
        ),
        (
            "Enchantment",
            "Red creatures get +1/+3 as long as you control a blue artifact.\nWhen there are no creatures on the battlefield, sacrifice this enchantment.",
        ),
        (
            "Enchantment",
            "As this enchantment enters, choose a color and an opponent.\nWhite creatures get +1/+1 as long as the chosen color is the most common color among nontoken permanents the chosen player controls but isn't tied for most common.\nWhen the chosen color isn't the most common color among nontoken permanents the chosen player controls or is tied for most common, sacrifice this enchantment.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000608",
            "name": "Generic Conditional Source",
            "layout": "normal", "type_line": type_line,
            "power": "2", "toughness": "2", "oracle_text": oracle,
        })
        .to_string();
        let card = compile_oracle_fixture(&source, &ruleset).expect("conditional card");
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let artifact = crate::OracleGrammarCompiler::shared()
            .expect("pinned grammar")
            .compile_cardpack_artifact(&source, &evidence)
            .expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("load");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{oracle}: {:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).expect("text"), oracle);
    }
}

fn colored_attack_costs_round_trip_through_the_artifact_without_source_prose() {
    let ruleset = default_ruleset().expect("ruleset");
    // Reminder text is stripped before compiling, so the canonical rendering
    // omits it. Both colored halves come from one typed selector.
    for (oracle, reminder) in [
        (
            "Green creatures can't attack unless their controller sacrifices a land of their choice for each green creature they control that's attacking.",
            " (This cost is paid as attackers are declared.)",
        ),
        (
            "Black creatures can't attack unless their controller sacrifices a land of their choice for each black creature they control that's attacking.",
            "",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000609",
            "name": "Generic Attack Cost Source",
            "layout": "normal",
            "type_line": "Enchantment",
            "oracle_text": format!("{oracle}{reminder}"),
        })
        .to_string();
        let card = compile_oracle_fixture(&source, &ruleset).expect("colored attack cost");
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let artifact = crate::OracleGrammarCompiler::shared()
            .expect("pinned grammar")
            .compile_cardpack_artifact(&source, &evidence)
            .expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("load");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{oracle}: {:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).expect("text"), oracle);
    }
}

#[test]
fn selected_permanent_effects_render_from_typed_axes() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"34c3aebe-a224-426a-ae06-f3145193313e","name":"Guardian Beast","layout":"normal","mana_cost":"{3}{B}","type_line":"Creature — Beast","oracle_text":"As long as this creature is untapped, noncreature artifacts you control can't be enchanted, they have indestructible, and other players can't gain control of them. This effect doesn't remove Auras already attached to those artifacts.","power":"2","toughness":"4"}"#;
    let compiled = compile_oracle_fixture(source, &ruleset).expect("selected permanent effects");
    let linked =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked rules");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("plain text"),
        "As long as this creature is untapped, noncreature artifacts you control can't be enchanted, they have indestructible, and other players can't gain control of them. This effect doesn't remove Auras already attached to those artifacts."
    );

    for oracle in [
        "Other tapped creatures you control have indestructible.",
        "Other untapped creatures you control have indestructible.",
        "Tapped creatures you control have indestructible.",
        "Untapped creatures you control have indestructible.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000900",
            "name": "Generic Qualified Grant", "layout": "normal",
            "type_line": "Creature", "power": "3", "toughness": "4",
            "oracle_text": oracle,
        })
        .to_string();
        let card = compile_oracle_fixture(&source, &ruleset).expect("qualified grant");
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let artifact = crate::OracleGrammarCompiler::shared()
            .expect("pinned grammar")
            .compile_cardpack_artifact(&source, &evidence)
            .expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("load");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{oracle}: {:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).expect("plain text"),
            oracle
        );
    }
}

#[test]
fn untapped_source_modifier_renders_without_stored_prose() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000302","name":"Generic Armored Beast","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Turtle","oracle_text":"This creature gets +0/+3 as long as it's untapped.","power":"2","toughness":"4"}"#;
    let compiled = compile_oracle_fixture(source, &ruleset).expect("untapped source modifier");
    let linked =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked rules");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("plain text"),
        "This creature gets +0/+3 as long as it's untapped."
    );
}

#[test]
fn characteristic_expression_renders_from_independent_numeric_and_power_toughness_lanes() {
    let ruleset = default_ruleset().expect("ruleset");
    let oracle = "Gaea's Avenger's power and toughness are each equal to 1 plus the number of artifacts your opponents control.";
    let source = format!(
        r#"{{"oracle_id":"a4b60080-3f80-4aeb-8bd9-7953e77aaf75","name":"Gaea's Avenger","layout":"normal","mana_cost":"{{1}}{{G}}{{G}}","type_line":"Creature — Treefolk","oracle_text":"{oracle}","power":"1+*","toughness":"1+*"}}"#
    );
    let compiled = compile_oracle_fixture(&source, &ruleset).expect("characteristic expression");
    let linked =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked rules");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("plain text"), oracle);
}

#[test]
fn stored_integer_choice_renders_from_scalar_expressions_and_optional_axes() {
    let ruleset = default_ruleset().expect("ruleset");
    let oracle = "As this creature enters, choose a number between 0 and 7.\nAt the beginning of your upkeep, you may choose a number between 0 and 7.\nShapeshifter's power is equal to the last chosen number and its toughness is equal to 7 minus that number.";
    let source = format!(
        r#"{{"oracle_id":"82a6d89d-9215-4540-b7d5-26cdd6afb05b","name":"Shapeshifter","layout":"normal","mana_cost":"{{6}}","type_line":"Artifact Creature — Shapeshifter","oracle_text":"{}","power":"*","toughness":"7-*"}}"#,
        oracle.replace('\n', "\\n")
    );
    let compiled = compile_oracle_fixture(&source, &ruleset).expect("stored integer choice");
    let linked =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked rules");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("plain text"), oracle);
}

#[test]
fn chosen_player_maximum_hand_size_renders_from_typed_axes() {
    let ruleset = default_ruleset().expect("ruleset");
    let oracle = "As this artifact enters, choose an opponent.\nThe chosen player's maximum hand size is four.";
    let oracle_json = oracle.replace('\n', "\\n");
    let source = format!(
        r#"{{"oracle_id":"4f04603f-8f91-405b-b6ac-d2b66f05e32f","name":"Cursed Rack","layout":"normal","mana_cost":"{{4}}","type_line":"Artifact","oracle_text":"{oracle_json}","keywords":[]}}"#
    );
    let compiled = compile_oracle_fixture(&source, &ruleset).expect("chosen maximum hand size");
    let linked =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked rules");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("plain text"), oracle);
}

#[test]
fn attached_activated_cost_reduction_renders_from_typed_axes() {
    crate::compiler_cost_modifier_tapped_target::tests::tapped_target_reductions_compile_render_and_roundtrip();
    let ruleset = default_ruleset().expect("ruleset");
    let oracle = "Enchant artifact\nEnchanted artifact's activated abilities cost {2} less to activate. This effect can't reduce the mana in that cost to less than one mana.";
    let oracle_json = oracle.replace('\n', "\\n");
    let source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-00000000011d","name":"Generic Power Aura","layout":"normal","mana_cost":"{{U}}{{U}}","type_line":"Enchantment — Aura","oracle_text":"{oracle_json}"}}"#
    );
    let compiled = compile_oracle_fixture(&source, &ruleset).expect("static cost reduction");
    let linked =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked rules");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("plain text"), oracle);
}

#[test]
fn attached_rule_lane_restrictions_render_from_typed_axes() {
    let ruleset = default_ruleset().expect("ruleset");
    let oracle = "Enchant creature\nEnchanted creature can't be blocked by artifact creatures.\nPrevent all damage that would be dealt to enchanted creature by artifact sources.\nEnchanted creature can't be the target of abilities from artifact sources.";
    let oracle_json = oracle.replace('\n', "\\n");
    let source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000000507","name":"Generic Artifact Ward","layout":"normal","mana_cost":"{{W}}","type_line":"Enchantment — Aura","oracle_text":"{oracle_json}","colors":["W"],"keywords":["Enchant"]}}"#
    );
    let compiled = compile_oracle_fixture(&source, &ruleset).expect("attached restrictions");
    let linked =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked rules");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("plain text"), oracle);
}
