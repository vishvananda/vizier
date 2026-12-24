use super::ActivationTiming;

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000107",
        "name": "Generic Outlast", "layout": "normal", "type_line": "Creature — Sliver",
        "mana_cost": "{W}", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": ["Outlast"],
    })
    .to_string()
}

#[test]
pub(crate) fn costs_compile_render_and_round_trip() {
    let rules = crate::default_ruleset().unwrap();
    for cost in ["{0}", "{W}", "{1}{B}", "{2}", "{3}{G}{G}"] {
        let text = format!("Outlast {cost}");
        let source = source(&format!(
            "{text} ({cost}, {{T}}: Put a +1/+1 counter on this creature. Outlast only as a sorcery.)"
        ));
        let compiled = crate::compile_json_line(&source, &rules).unwrap();
        assert!(compiled.card.keywords.is_empty());
        assert_eq!(compiled.abilities.len(), 1);
        let spec = &compiled.abilities[0].spec;
        let activation = spec.activation.as_ref().unwrap();
        assert!(activation.taps_source);
        assert_eq!(activation.timing, ActivationTiming::Sorcery);
        assert!(spec.targets.is_empty());
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let decoded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&decoded.catalog, crate::ReminderPolicy::None)
            .render_card(decoded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&decoded.catalog).unwrap(), text);
    }
}

#[test]
pub(crate) fn grants_use_shared_selection_and_the_same_activation() {
    let rules = crate::default_ruleset().unwrap();
    for subject in [
        "Other Sliver creatures you control",
        "Elf creatures",
        "Creatures you control",
    ] {
        let text = format!("Outlast {{2}}\n{subject} have outlast {{W}}.");
        let compiled = crate::compile_json_line(&source(&text), &rules).unwrap();
        let granted = compiled
            .abilities
            .iter()
            .find(|ability| !ability.intrinsic)
            .expect("granted outlast");
        let activation = granted.spec.activation.as_ref().unwrap();
        assert!(activation.taps_source);
        assert_eq!(activation.timing, ActivationTiming::Sorcery);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let grant = catalog
            .abilities
            .iter()
            .find(|ability| !ability.static_contributions.is_empty())
            .unwrap();
        let selector = &grant.static_contributions[0].selector;
        assert_eq!(
            selector.permanent_types,
            [catalog.registries.card_types.id_for("Creature").unwrap()]
        );
        if subject == "Other Sliver creatures you control" {
            assert_eq!(
                selector.subtypes,
                [catalog.registries.subtypes.id_for("Sliver").unwrap()]
            );
            assert_eq!(
                selector.controller,
                crate::StaticControllerScope::SourceController
            );
            assert_eq!(
                selector.object_relation,
                crate::StaticObjectRelation::OtherThanSource
            );
        }
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}
