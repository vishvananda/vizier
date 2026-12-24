use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture, default_ruleset,
    normalize_oracle_for_comparison, ruleset_for_cards,
};

/// The compiled keyword order and the rendered text of one source row, and
/// whether the set refresh's Oracle comparison accepts that text.
fn compiled(source: &serde_json::Value) -> (Vec<String>, String, bool) {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(&source.to_string(), &ruleset).expect("source compiles");
    let keywords = compiled.card.keywords.clone();
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let rendered = report.plain_text(&catalog).expect("rules text");
    let source_keywords: Vec<String> =
        serde_json::from_value(source["keywords"].clone()).expect("keywords");
    let oracle = source["oracle_text"].as_str().expect("text");
    let matches = normalize_oracle_for_comparison(&rendered, &source_keywords).expect("rendered")
        == normalize_oracle_for_comparison(oracle, &source_keywords).expect("oracle");
    (keywords, rendered, matches)
}

#[test]
fn a_keyword_action_in_the_source_list_keeps_the_printed_keyword_order() {
    crate::compiler_collect_evidence_activation_tests::evidence_cost_composes_and_round_trips_without_becoming_a_resolution_payment();
    crate::compiler_collect_evidence_activation_tests::printed_characteristic_rewards_compile_from_generic_subjects();
    crate::compiler_collect_evidence_additional::tests::additional_evidence_thresholds_round_trip_and_render_without_native_operations();
    crate::compiler_collect_evidence::tests::reflexive_and_alternative_costs_round_trip_from_generic_oracle();
    crate::compiler_collect_evidence::tests::ward_threshold_cost_round_trips_and_renders_from_typed_payment();
    crate::compiler_collect_evidence::tests::optional_instruction_and_collection_trigger_round_trip_and_render();
    crate::compiler_parameterized_keyword_order::assert_costed_keyword_preserves_printed_order();
    // Scryfall lists Regenerate, which the text prints only inside the activated ability. The
    // printed keywords keep their order and the action follows them (set refresh, 2026-09-26).
    let troll = serde_json::json!({
        "oracle_id": "8661d773-3b92-4fcf-8ffc-aced1ff7be8a", "name": "Trestle Troll",
        "layout": "normal", "mana_cost": "{1}{B}{G}", "type_line": "Creature — Troll",
        "oracle_text": "Defender\nReach (This creature can block creatures with flying.)\n{1}{B}{G}: Regenerate this creature.",
        "power": "1", "toughness": "4", "keywords": ["Reach", "Regenerate", "Defender"],
    });
    let (keywords, rendered, matches) = compiled(&troll);
    assert_eq!(keywords, ["Defender", "Reach", "Regenerate"]);
    assert_eq!(
        rendered,
        "Defender, Reach\n{1}{B}{G}: Regenerate this creature."
    );
    assert!(matches, "{rendered}");

    let wall = serde_json::json!({
        "oracle_id": "4844312c-3c9d-4ca1-986d-4ad35e68454e", "name": "Living Wall",
        "layout": "normal", "mana_cost": "{4}", "type_line": "Artifact Creature — Wall",
        "oracle_text": "Defender (This creature can't attack.)\n{1}: Regenerate this creature.",
        "power": "0", "toughness": "6", "keywords": ["Regenerate", "Defender"],
    });
    let (keywords, rendered, matches) = compiled(&wall);
    assert_eq!(keywords, ["Defender", "Regenerate"]);
    assert!(matches, "{rendered}");

    crate::compiler_transform_keyword_order_tests::assert_transform_layout_marker_does_not_hide_printed_keyword_order();
    crate::compiler_craft::activated_tests::activated_materials_compile_render_and_round_trip();
    crate::compiler_craft::activated_tests::unsupported_material_predicates_are_refused();
    crate::compiler_craft::activated_tests::crafted_abilities_and_copy_trigger_compile_round_trip();
    crate::compiler_craft::tests::recipes_compile_render_and_artifact_round_trip();
    crate::compiler_craft::tests::standard_reminder_and_keyword_metadata_are_not_second_abilities();
}

#[test]
fn a_one_line_keyword_list_keeps_its_order() {
    attached_grants_do_not_become_intrinsic_and_lists_round_trip();
    crate::rules_text_keyword_position_tests::mixed_keyword_and_typed_clause_render_in_oracle_order(
    );
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000f1a", "name": "Any Flash Flyer",
        "layout": "normal", "mana_cost": "{2}{U}", "type_line": "Creature — Bird",
        "oracle_text": "Flash\nFlying", "power": "2", "toughness": "2",
        "keywords": ["Flying", "Flash"],
    });
    let (keywords, rendered, matches) = compiled(&source);
    assert_eq!(keywords, ["Flash", "Flying"]);
    assert!(matches, "{rendered}");
    let reminder = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000f1c", "name": "Reminder Sentinel",
        "layout": "normal", "mana_cost": "{2}{W}", "type_line": "Creature — Human Soldier",
        "oracle_text": "First strike, vigilance (Attacking doesn't cause this creature to tap.)",
        "power": "2", "toughness": "2", "keywords": ["First strike", "Vigilance"],
    });
    let (_, rendered, matches) = compiled(&reminder);
    assert_eq!(rendered, "First strike, Vigilance");
    assert!(matches, "{rendered}");

    static_selector_rendering_survives_artifact_roundtrip();
    let subtype_lord = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000f1d", "name": "Subtype Marshal",
        "layout": "normal", "mana_cost": "{3}{W}{W}", "type_line": "Creature — Human Soldier",
        "oracle_text": "Vigilance\nOther Soldier creatures you control get +1/+1 and have vigilance.",
        "power": "3", "toughness": "3", "keywords": ["Vigilance"],
    });
    let (_, rendered, matches) = compiled(&subtype_lord);
    assert_eq!(
        rendered,
        "Vigilance\nOther Soldier creatures you control get +1/+1 and have vigilance."
    );
    assert!(matches, "{rendered}");
    let mut one_line = source;
    one_line["oracle_text"] = "Flash, flying".into();
    let (keywords, rendered, matches) = compiled(&one_line);
    assert_eq!(keywords, ["Flash", "Flying"]);
    assert!(matches, "{rendered}");
    affinity_order_survives_catalog_roundtrip_and_current_rendering();
    bestow_keyword_order_survives_catalog_and_current_rendering();
    ward_order_survives_catalog_roundtrip_and_current_rendering();
}

fn attached_grants_do_not_become_intrinsic_and_lists_round_trip() {
    for text in [
        "Enchant creature\nEnchanted creature has flying, first strike, and vigilance.",
        "Equipped creature has flying and haste.\nEquip {1}",
        "Equipped creature has first strike, trample, and haste.\nEquip {1}",
        "Equipped creature has defender, flying, and first strike.\nEquip {2}",
        "Equipped creature has vigilance, trample, and haste.\nEquip {1}",
        "Equipped creature gets +2/+0 and has first strike, vigilance, trample, and haste.\nEquip {3}",
    ] {
        let aura = text.starts_with("Enchant");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ab81",
            "name": "Generic Attached Keyword List", "layout": "normal", "mana_cost": "{3}",
            "type_line": if aura { "Enchantment — Aura" } else { "Artifact — Equipment" },
            "oracle_text": text,
            "keywords": if aura { vec!["Enchant", "Flying", "First strike", "Vigilance"] }
                else { vec!["Equip", "Flying", "First strike", "Vigilance", "Trample", "Haste", "Defender"] },
        });
        let (keywords, rendered, matches) = compiled(&source);
        assert!(matches, "{text}: {rendered}");
        assert!(
            keywords
                .iter()
                .all(|keyword| matches!(keyword.as_str(), "Enchant" | "Equip")),
            "{keywords:?}"
        );
    }
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ab82",
        "name": "Generic Keyword Faces", "layout": "modal_dfc",
        "keywords": ["First strike", "Flying", "Vigilance"],
        "card_faces": [
            { "name": "Generic Keyword Front", "type_line": "Creature", "mana_cost": "{2}",
              "power": "2", "toughness": "2", "oracle_text": "First strike" },
            { "name": "Generic Keyword Back", "type_line": "Enchantment — Aura", "mana_cost": "{W}",
              "oracle_text": "Enchant creature\nEnchanted creature has flying, first strike, and vigilance." },
        ],
    });
    let ruleset = default_ruleset().unwrap();
    let card = compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
    assert!(card.card.keywords.contains(&"First strike".to_owned()));
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &linked).unwrap();
    assert_eq!(catalog.faces[0].keywords.len(), 1);
    assert!(catalog.faces[1].keywords.is_empty());
}

#[test]
fn another_unplaced_keyword_leaves_the_source_order() {
    // Raw normalization retains metadata order; compilation places valid parameterized clauses.
    compound_protection_preserves_keyword_order_and_roundtrips();
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000f1b", "name": "Any Protected Reacher",
        "layout": "normal", "mana_cost": "{1}{G}", "type_line": "Creature — Insect",
        "oracle_text": "Flash\nReach, protection from blue", "power": "2", "toughness": "2",
        "keywords": ["Reach", "Protection", "Flash"],
    });
    let normalized =
        crate::normalize(serde_json::from_value(source).expect("source")).expect("normalizes");
    assert_eq!(normalized.keywords, ["Reach", "Protection", "Flash"]);
    crate::compiler_protection_keyword_order_tests::
        assert_protection_and_first_strike_render_in_source_order();
}

fn affinity_order_survives_catalog_roundtrip_and_current_rendering() {
    let affinity =
        "Affinity for artifacts (This spell costs {1} less to cast for each artifact you control.)";
    for (text, keywords) in [
        (format!("{affinity}\nFlying"), vec!["Flying", "Affinity"]),
        (format!("Flying\n{affinity}"), vec!["Affinity", "Flying"]),
        (
            format!("{affinity}\nDouble strike"),
            vec!["Double strike", "Affinity"],
        ),
        (
            format!("Double strike\n{affinity}"),
            vec!["Affinity", "Double strike"],
        ),
        (
            format!("Flash\n{affinity}\n{{T}}: Target creature gets +0/+1 until end of turn."),
            vec!["Affinity", "Flash"],
        ),
    ] {
        let keywords = keywords.into_iter().map(str::to_owned).collect::<Vec<_>>();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000aff1",
            "name": "Generic Affinity Flyer", "layout": "normal",
            "mana_cost": "{4}", "type_line": "Artifact Creature — Golem",
            "oracle_text": text, "power": "2", "toughness": "4", "keywords": keywords,
        });
        let ruleset = default_ruleset().expect("ruleset");
        let compiled =
            crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compiled");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence)
            .expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("loaded");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encoded"), bytes);
        let catalog = &loaded.catalog;
        let card = &catalog.cards[0];
        let face = catalog.face(card.default_face).expect("face");
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let renderer = RulesTextRenderer::new(catalog, policy);
            let report = renderer.render_card(card.id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let printed = report.plain_text(catalog).expect("printed");
            let current = renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
            assert!(current.is_complete(), "{:?}", current.errors);
            assert_eq!(current.plain_text(catalog).expect("current"), printed);
            assert_eq!(
                normalize_oracle_for_comparison(&printed, &keywords).expect("printed"),
                normalize_oracle_for_comparison(&text, &keywords).expect("source"),
                "{printed}"
            );
        }
    }
}

fn bestow_keyword_order_survives_catalog_and_current_rendering() {
    for (keyword, keyword_first, has_bonus) in [
        ("Lifelink", false, true),
        ("Menace", false, true),
        ("Reach", false, true),
        ("Trample", false, true),
        ("Vigilance", false, true),
        ("Lifelink", true, true),
        ("Lifelink", false, false),
        ("Lifelink", true, false),
    ] {
        let mut text = if keyword_first {
            format!("{keyword}\nBestow {{3}}{{W}}")
        } else {
            format!("Bestow {{3}}{{W}}\n{keyword}")
        };
        if has_bonus {
            text.push_str("\nEnchanted creature gets +1/+1 and has ");
            text.push_str(&keyword.to_ascii_lowercase());
            text.push('.');
        }
        let keywords = vec![keyword.to_owned(), "Bestow".to_owned()];
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000007106",
            "name": "Generic Ordered Bestow Gift", "layout": "normal",
            "mana_cost": "{W}", "type_line": "Enchantment Creature — Spirit",
            "oracle_text": text, "power": "1", "toughness": "1", "keywords": keywords,
        });
        let ruleset = default_ruleset().expect("ruleset");
        let compiled =
            crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compiled");
        assert_eq!(compiled.card.keywords, [keyword]);
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence)
            .expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("loaded");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encoded"), bytes);
        let catalog = &loaded.catalog;
        let card = &catalog.cards[0];
        let face = catalog.face(card.default_face).expect("face");
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let renderer = RulesTextRenderer::new(catalog, policy);
            let report = renderer.render_card(card.id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let printed = report.plain_text(catalog).expect("printed");
            let current = renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
            assert!(current.is_complete(), "{:?}", current.errors);
            assert_eq!(current.plain_text(catalog).expect("current"), printed);
            assert_eq!(
                normalize_oracle_for_comparison(&printed, &keywords).expect("printed"),
                normalize_oracle_for_comparison(&text, &keywords).expect("source"),
                "{printed}"
            );
        }
    }
}

#[test]
fn the_landwalk_umbrella_keeps_the_printed_keyword_order() {
    // Scryfall lists Landwalk beside the printed Islandwalk, which the text never prints alone.
    // It keeps its source slot and the printed order stands (Inkwell Leviathan, 2026-10-05).
    let source = serde_json::json!({
        "oracle_id": "dbdd0963-b395-4cb8-ad9a-ed85a3e9f2e5", "name": "Inkwell Leviathan",
        "layout": "normal", "mana_cost": "{7}{U}{U}", "type_line": "Artifact Creature — Leviathan",
        "oracle_text": "Trample\nIslandwalk (This creature can't be blocked as long as defending player controls an Island.)\nShroud (This creature can't be the target of spells or abilities.)",
        "power": "7", "toughness": "11", "keywords": ["Landwalk", "Shroud", "Trample", "Islandwalk"],
    });
    let (keywords, rendered, matches) = compiled(&source);
    assert_eq!(keywords, ["Landwalk", "Trample", "Islandwalk", "Shroud"]);
    assert_eq!(rendered, "Trample, Islandwalk, Shroud");
    assert!(matches, "{rendered}");

    // A face already in printed order compiles exactly as before.
    let wraith = serde_json::json!({
        "oracle_id": "508248d1-09a4-4e41-a4c9-286618e5061e", "name": "Bog Wraith",
        "layout": "normal", "mana_cost": "{3}{B}", "type_line": "Creature — Wraith",
        "oracle_text": "Swampwalk (This creature can't be blocked as long as defending player controls a Swamp.)",
        "power": "3", "toughness": "3", "keywords": ["Landwalk", "Swampwalk"],
    });
    let (keywords, rendered, matches) = compiled(&wraith);
    assert_eq!(keywords, ["Landwalk", "Swampwalk"]);
    assert!(matches, "{rendered}");
}

fn ward_order_survives_catalog_roundtrip_and_current_rendering() {
    let ruleset = default_ruleset().expect("ruleset");
    for (keyword, cost) in [("Daybound", 1), ("Nightbound", 3)] {
        for ward_first in [true, false] {
            let ward = format!("Ward {{{cost}}}");
            let oracle = if ward_first {
                format!("{ward}\n{keyword}")
            } else {
                format!("{keyword}\n{ward}")
            };
            for name in ["Generic Bound Guardian", "Unrelated Bound Guardian"] {
                let keywords = vec![keyword.to_owned(), "Ward".to_owned()];
                let source = serde_json::json!({
                    "oracle_id": "00000000-0000-4000-8000-000000007290",
                    "name": name, "layout": "normal", "mana_cost": "{2}{G}",
                    "type_line": "Creature", "power": "3", "toughness": "3",
                    "keywords": keywords, "oracle_text": oracle,
                });
                let compiled =
                    crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compiled");
                let evidence =
                    crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
                let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence)
                    .expect("artifact");
                let loaded = crate::load_cardpack(&bytes).expect("loaded");
                assert_eq!(crate::encode_cardpack(&loaded).expect("encoded"), bytes);
                let catalog = &loaded.catalog;
                let card = &catalog.cards[0];
                let face = catalog.face(card.default_face).expect("face");
                for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
                    let renderer = RulesTextRenderer::new(catalog, policy);
                    let report = renderer.render_card(card.id);
                    assert!(report.is_complete(), "{:?}", report.errors);
                    let printed = report.plain_text(catalog).expect("printed");
                    let current =
                        renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
                    assert!(current.is_complete(), "{:?}", current.errors);
                    assert_eq!(current.plain_text(catalog).expect("current"), printed);
                    assert_eq!(
                        normalize_oracle_for_comparison(&printed, &keywords).expect("printed"),
                        normalize_oracle_for_comparison(&oracle, &keywords).expect("Oracle"),
                        "{printed}",
                    );
                }
            }
        }
    }
}

fn compound_protection_preserves_keyword_order_and_roundtrips() {
    let ruleset = default_ruleset().expect("ruleset");
    for (text, metadata) in [
        (
            "Flying, first strike, vigilance, lifelink, protection from red and from green",
            vec![
                "Flying",
                "Lifelink",
                "Vigilance",
                "First strike",
                "Protection",
            ],
        ),
        (
            "Flying, first strike, vigilance, trample, haste, protection from black and from red",
            vec![
                "Flying",
                "Vigilance",
                "First strike",
                "Protection",
                "Haste",
                "Trample",
            ],
        ),
        (
            "Flying, first strike, protection from blue",
            vec!["Protection", "First strike", "Flying"],
        ),
        (
            "Protection from blue and from black, flying, first strike",
            vec!["First strike", "Flying", "Protection"],
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ab23",
            "name": "Generic Compound Protected Flyer", "layout": "normal",
            "mana_cost": "{3}{W}", "type_line": "Creature — Bird",
            "oracle_text": text, "power": "3", "toughness": "3",
            "keywords": metadata,
        });
        let original =
            crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compiled");
        let (keywords, text_without_reminders, matches) = compiled(&source);
        assert!(matches, "{text_without_reminders}");
        if text.starts_with("Protection") {
            assert_eq!(keywords, ["Protection", "Flying", "First strike"]);
        } else {
            assert_eq!(&keywords[..2], ["Flying", "First strike"]);
            assert_eq!(keywords.last().expect("protection"), "Protection");
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&original)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence)
            .expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("loaded");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encoded"), bytes);
        let catalog = &loaded.catalog;
        let card = &catalog.cards[0];
        let face = catalog.face(card.default_face).expect("face");
        let source_keywords = metadata.into_iter().map(str::to_owned).collect::<Vec<_>>();
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let renderer = RulesTextRenderer::new(catalog, policy);
            let printed = renderer.render_card(card.id);
            assert!(printed.is_complete(), "{:?}", printed.errors);
            let printed = printed.plain_text(catalog).expect("printed");
            let current = renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
            assert!(current.is_complete(), "{:?}", current.errors);
            assert_eq!(
                current.plain_text(catalog).expect("current"),
                printed,
                "{text}"
            );
            // With reminders, a node-lowered keyword line renders one
            // keyword to a line, which the normalized comparison does not
            // fold back into the printed line.
            if policy == ReminderPolicy::None {
                assert_eq!(
                    normalize_oracle_for_comparison(&printed, &source_keywords).expect("printed"),
                    normalize_oracle_for_comparison(text, &source_keywords).expect("source"),
                    "{text}"
                );
            }
        }
    }
}

fn static_selector_rendering_survives_artifact_roundtrip() {
    let ruleset = default_ruleset().expect("ruleset");
    for text in [
        "Green creatures you control get +1/+1.",
        "Legendary creatures you control get +2/+2.",
        "Other green creatures you control get +1/+1.",
        "Other Soldier creatures you control get +1/+1 and have vigilance.",
        "Other Minotaur creatures you control get +1/+1 and have trample.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ab24",
            "name": "Generic Selector Anthem", "layout": "normal",
            "mana_cost": "{3}{W}", "type_line": "Enchantment",
            "oracle_text": text, "keywords": [],
        });
        let compiled =
            crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compiled");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence)
            .expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("loaded");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encoded"), bytes);
        let catalog = &loaded.catalog;
        let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
        let report = renderer.render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let printed = report.plain_text(catalog).expect("text");
        assert_eq!(printed, text);
    }
}
