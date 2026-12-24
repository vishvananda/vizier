use crate::{
    PermanentType, ReminderPolicy, RulesTextRenderer,
    StaticControllerScope, StaticObjectRelation,
};

pub(super) fn assert_all_subtype_static_power_toughness_buffs_select_every_matching_creature() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (oracle_id, name, oracle_text, expected_power, expected_toughness) in [
        (
            "00000000-0000-0000-0000-000000000614",
            "Generic Blade Anthem",
            "All Sliver creatures get +1/+0.",
            1,
            0,
        ),
        (
            "00000000-0000-0000-0000-000000000615",
            "Generic Bonesplitter Anthem",
            "All Sliver creatures get +2/+0.",
            2,
            0,
        ),
        (
            "00000000-0000-0000-0000-000000000616",
            "Generic Might Anthem",
            "All Sliver creatures get +2/+2.",
            2,
            2,
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{2}}{{R}}","type_line":"Enchantment","oracle_text":"{oracle_text}"}}"#
        );
        let compiled = crate::compile_json_line(&source, &ruleset).expect("sliver anthem");
        assert!(crate::catalog_builder::display::is_node_lowered(
            &compiled.abilities[0]
        ));
        let ability = &compiled.abilities[0];
        let selector = ability.static_selector.as_ref().expect("typed selector");
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(crate::StaticOperation::ModifyPowerToughness {
                power: expected_power,
                toughness: expected_toughness,
                keyword: None
            })
        );
        assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        assert_eq!(selector.subtypes, ["Sliver"]);
        assert_eq!(selector.controller, StaticControllerScope::Any);
        assert_eq!(selector.object_relation, StaticObjectRelation::Any);
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked sliver anthem ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("sliver anthem catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert_eq!(
            report
                .plain_text(&catalog)
                .expect("sliver anthem rules text"),
            oracle_text
        );
    }
}

#[test]
fn subtype_anthem_and_opponent_poison_pump_compile_together() {
    crate::compiler::magemark_tests::assert_attachment_rule_compilation();

    attacking_pirates_compile_and_render();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000777","name":"Generic Poison Sliver","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Sliver","oracle_text":"All Sliver creatures get +1/+1.\nThis creature gets +1/+1 for each poison counter your opponents have.","power":"1","toughness":"1"}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("both static abilities");
    assert_eq!(compiled.abilities.len(), 2);
    controlled_modifiers_render_rules_text();
}

fn attacking_pirates_compile_and_render() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000391","name":"Generic Attacking Pirate Anthem","layout":"normal","mana_cost":"{2}","type_line":"Enchantment","oracle_text":"Attacking Pirates you control get +2/+0."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("attacking subtype anthem");
    assert_eq!(compiled.abilities.len(), 1);
    let selector = compiled.abilities[0].static_selector.as_ref().expect("attacking Pirate selector");
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(selector.object_relation, StaticObjectRelation::Any);
    assert_eq!(selector.subtypes, ["Pirate"]);
    assert!(selector.attacking);
    let linked = crate::ruleset_for_cards(&crate::default_ruleset().expect("ruleset"), std::slice::from_ref(&compiled))
        .expect("attacking anthem ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("attacking anthem catalog");
    let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert_eq!(rendered.plain_text(&catalog).expect("rules text"), "Attacking Pirates you control get +2/+0.");
}

fn controlled_modifiers_render_rules_text() {
    let ruleset = crate::default_ruleset().expect("ruleset");

    for text in [
        "Creatures you control get +0/+1.",
        "Other Giant creatures you control get +2/+2 and have trample.",
        "Other Kithkin creatures you control get +1/+1.",
        "Other Kobold creatures you control get +0/+1 and have trample.",
        "Other Kobold creatures you control get +1/+0.",
        "Other Merfolk creatures you control get +1/+1 and have islandwalk.",
        "Attacking Pirates you control get +2/+0.",
        "Elves you control get +2/+0.",
        "Other Elves you control get +1/+1.",
        "Dwarves you control get +1/+0.",
        "Mice you control get +1/+1.",
        "Elf creatures you control get +2/+0.",
        "Other Cats you control get +2/+1.",
        "Other Dinosaurs you control get +1/+1.",
        "Creatures you control get +0/+1.\nSacrifice this enchantment: Return target creature to its owner's hand.",
        "Creatures you control get +1/-1.",
        "Snow creatures you control get +1/+0.",
        "Creatures you control have haste.\nLegendary creatures you control get +1/+0.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000888",
            "name": "Generic Controlled Modifier", "layout": "normal",
            "mana_cost": "{1}{R}", "type_line": "Enchantment", "oracle_text": text,
        });
        let compiled =
            crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compile");
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![compiled],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .expect("catalog")
        .catalog;
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert_eq!(rendered.plain_text(&catalog).expect("rules text"), text);
        let standard = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        // A node-lowered ability prints its Oracle text, which has no
        // reminder text.
        assert_eq!(
            standard.plain_text(&catalog).expect("standard rules text"),
            text
        );
    }
}
