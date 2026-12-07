use crate::{
    AbilityAst, EffectSpec, PermanentType, ReminderPolicy, RulesTextRenderer,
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
        assert_eq!(compiled.abilities[0].syntax_form, "static.modify_power_toughness_subtype");
        assert_eq!(compiled.abilities[0].mechanic_id, "continuous.static_power_toughness_all_subtype");
        let AbilityAst::StaticEffects { effects, .. } = &compiled.abilities[0].ast else {
            panic!("static effects");
        };
        let [
            EffectSpec::StaticPowerToughness {
                power,
                toughness,
                selector,
                keyword: None,
            },
        ] = effects.as_slice()
        else {
            panic!("one subtype-scoped power/toughness effect");
        };
        assert_eq!((*power, *toughness), (expected_power, expected_toughness));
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
    use crate::ability_spec::CounterCountSource;
    crate::compiler::magemark_tests::assert_attachment_rule_compilation();

    attacking_pirates_preserve_the_full_selector();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000777","name":"Generic Poison Sliver","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Sliver","oracle_text":"All Sliver creatures get +1/+1.\nThis creature gets +1/+1 for each poison counter your opponents have.","power":"1","toughness":"1"}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("both static abilities");
    assert_eq!(compiled.abilities.len(), 2);
    assert_eq!(
        compiled.abilities[0].syntax_form,
        "static.modify_power_toughness_subtype"
    );
    assert_eq!(
        compiled.abilities[0].mechanic_id,
        "continuous.static_power_toughness_all_subtype"
    );
    assert!(matches!(
        compiled.abilities[1].spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::ScaleCharacteristicsByCounters {
                count_source: CounterCountSource::Opponents,
                ..
            }
        )]
    ));

    let source_counter = crate::compiler_static_power_toughness::compile_static_fixture(
        "All creatures get +1/+1 for each charge counter on this artifact.",
        "Artifact",
    );
    let AbilityAst::StaticEffects { effects, .. } = &source_counter.ast else {
        panic!("source counter static ability");
    };
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ScaleCharacteristicsByCounters {
                count_source: CounterCountSource::Source,
                ..
            }
        )]
    ));
    controlled_modifiers_preserve_selectors_and_rules_text();
}

fn attacking_pirates_preserve_the_full_selector() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000391","name":"Generic Attacking Pirate Anthem","layout":"normal","mana_cost":"{2}","type_line":"Enchantment","oracle_text":"Attacking Pirates you control get +2/+0."}"#;
    let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
        .expect("attacking subtype anthem");
    assert_eq!(compiled.abilities.len(), 1);
    let AbilityAst::StaticEffects { effects, .. } = &compiled.abilities[0].ast else {
        panic!("static anthem");
    };
    let [
        EffectSpec::StaticPowerToughness {
            power,
            toughness,
            selector,
            keyword: None,
        },
    ] = effects.as_slice()
    else {
        panic!("one selected power/toughness contribution");
    };
    assert_eq!((*power, *toughness), (2, 0));
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(selector.object_relation, StaticObjectRelation::Any);
    assert_eq!(selector.subtypes, ["Pirate"]);
    assert!(selector.attacking);
}

fn controlled_modifiers_preserve_selectors_and_rules_text() {
    let ruleset = crate::default_ruleset().expect("ruleset");

    let checked = [
        ("Creatures you control get +0/+1.", 0, 1, None, None, false),
        (
            "Other Giant creatures you control get +2/+2 and have trample.",
            2,
            2,
            Some("Giant"),
            Some(crate::GrantedKeyword::Trample),
            true,
        ),
        (
            "Other Kithkin creatures you control get +1/+1.",
            1,
            1,
            Some("Kithkin"),
            None,
            true,
        ),
        (
            "Other Kobold creatures you control get +0/+1 and have trample.",
            0,
            1,
            Some("Kobold"),
            Some(crate::GrantedKeyword::Trample),
            true,
        ),
        (
            "Other Kobold creatures you control get +1/+0.",
            1,
            0,
            Some("Kobold"),
            None,
            true,
        ),
        (
            "Other Merfolk creatures you control get +1/+1 and have islandwalk.",
            1,
            1,
            Some("Merfolk"),
            Some(crate::GrantedKeyword::Islandwalk),
            true,
        ),
    ];
    let render_only = [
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
    ];
    for (text, expected) in checked.into_iter()
        .map(|(text, power, toughness, subtype, keyword, other)| {
            (text, Some((power, toughness, subtype, keyword, other)))
        })
        .chain(render_only.into_iter().map(|text| (text, None)))
    {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000888",
            "name": "Generic Controlled Modifier", "layout": "normal",
            "mana_cost": "{1}{R}", "type_line": "Enchantment", "oracle_text": text,
        });
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compile");
        if let Some((power, toughness, subtype, keyword, other)) = expected {
            let AbilityAst::StaticEffects { effects, .. } = &compiled.abilities[0].ast else {
                panic!("expected a static effect for {text:?}");
            };
            let [
                EffectSpec::StaticPowerToughness {
                    power: actual_power,
                    toughness: actual_toughness,
                    selector,
                    keyword: actual_keyword,
                },
            ] = effects.as_slice()
            else {
                panic!("expected one typed modifier for {text:?}");
            };
            assert_eq!((*actual_power, *actual_toughness), (power, toughness));
            assert_eq!(selector.controller, StaticControllerScope::SourceController);
            assert_eq!(
                selector.object_relation,
                if other {
                    StaticObjectRelation::OtherThanSource
                } else {
                    StaticObjectRelation::Any
                }
            );
            assert_eq!(
                selector
                    .subtypes
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                subtype.into_iter().collect::<Vec<_>>()
            );
            assert_eq!(*actual_keyword, keyword, "{text}");
        }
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
        let expected = if text.ends_with("islandwalk.") {
            format!(
                "{text} (They can't be blocked as long as defending player controls an Island.)"
            )
        } else {
            text.to_owned()
        };
        assert_eq!(
            standard.plain_text(&catalog).expect("standard rules text"),
            expected
        );
    }
}
