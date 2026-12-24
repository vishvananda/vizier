use crate::{AbilityZone, ReminderPolicy, RulesTextRenderer, TriggerSubject};

#[test]
fn printed_oscorp_graveyard_entry_life_compiles_and_renders() {
    let source = r#"{"oracle_id":"f432eb6a-f1bf-4ce7-b915-1488dccb4bb9","name":"Oscorp Industries","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"This land enters tapped.\nWhen this land enters from a graveyard, you lose 2 life.\n{T}: Add {U}, {B}, or {R}.\nMayhem (You may play this card from your graveyard if you discarded it this turn. Timing rules still apply.)","keywords":["Mayhem"]}"#;
    let rules = crate::default_ruleset().unwrap();
    let source: crate::CardSource = serde_json::from_str(source).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{card:?}");
    let card = card.expect("complete Oscorp printing");
    let ability = &card.abilities[1];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, TriggerSubject::Source);
    assert_eq!(trigger.from_zone, Some(AbilityZone::Graveyard));
    assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
    assert!(trigger.observation_condition.is_none());
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, vizier_rules::Operation::ConstInt { value: -2, .. }))
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::LifeChange,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert!(
        rendered
            .plain_text(&catalog)
            .unwrap()
            .contains("When this land enters from a graveyard, you lose 2 life.")
    );
}

pub(super) fn assert_source_life_triggers(ruleset: &vizier_rules::Ruleset) {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000011d","name":"Any Grandeur Enchantment","layout":"normal","mana_cost":"{3}{U}","type_line":"Enchantment","oracle_text":"When this enchantment enters, you gain 20 life.\nWhen this enchantment leaves the battlefield, you lose 20 life."}"#;
    let card = crate::compile_oracle_fixture(source, ruleset).expect("source life triggers");
    assert_eq!(card.abilities.len(), 2);
    assert!(card.abilities.iter().all(|ability| {
        ability
            .spec
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::ZoneChange)
            && ability.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::LifeChange,
                        ..
                    }
                )
            })
    }));
    let linked = crate::ruleset_for_cards(ruleset, std::slice::from_ref(&card))
        .expect("linked source life trigger ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("source life trigger catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("source life text"),
        "When this enchantment enters, you gain 20 life.\nWhen this enchantment leaves the battlefield, you lose 20 life."
    );
    assert_entry_life_variants(ruleset);
    crate::compiler_triggers::source_life::tests::entry_loss_compiles_lowers_and_renders_printed_amounts();
    crate::compiler_triggers::source_life::tests::entry_loss_artifact_roundtrip_preserves_trigger_and_rendering();
}

fn assert_entry_life_variants(ruleset: &vizier_rules::Ruleset) {
    for (noun, type_line, mana_cost, stats, amount) in [
        (
            "creature",
            "Creature — Cleric",
            "{W}",
            ",\"power\":\"1\",\"toughness\":\"1\"",
            2,
        ),
        ("artifact", "Artifact", "{1}", "", 3),
        ("enchantment", "Enchantment", "{W}", "", 4),
        ("land", "Land", "", "", 5),
    ] {
        let oracle_text = format!("When this {noun} enters, you gain {amount} life.");
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000011e","name":"Generic Entry Life {noun}","layout":"normal","mana_cost":"{mana_cost}","type_line":"{type_line}","oracle_text":"{oracle_text}"{stats}}}"#
        );
        let card = crate::compiler::compile_oracle_fixture(&source, ruleset)
            .expect("source entry life trigger");
        let ability = &card.abilities[0];
        let trigger = ability.spec.trigger.as_ref().expect("entry trigger");
        assert_eq!(trigger.subject, TriggerSubject::Source);
        assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
        assert_eq!(trigger.from_zone, None);
        let [controller] = ability.program.parameters.as_slice() else {
            panic!(
                "expected controller parameter: {:?}",
                ability.program.parameters
            );
        };
        assert!(matches!(ability.program.operations.as_slice(), [
            vizier_rules::Operation::ConstInt { out, value },
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::LifeChange, inputs,
            },
            vizier_rules::Operation::Return,
        ] if *value == amount && inputs.as_slice() == [*controller, *out]));
        let linked = crate::ruleset_for_cards(ruleset, std::slice::from_ref(&card))
            .expect("linked entry life ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("entry life catalog");
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("entry life text"),
            oracle_text
        );
    }
}
