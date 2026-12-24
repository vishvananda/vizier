//! Printed damage subjects survive as attributed display tokens.
//! Artifact loading has no Oracle sidecar.
pub(super) fn named_damage_subjects_survive_artifact_and_text_round_trips() {
    let ruleset = crate::default_ruleset().unwrap();
    for (index, name) in ["Generic, Flame Student", "Another, Flame Student"]
        .into_iter()
        .enumerate()
    {
        let short = name
            .split_once(", ")
            .or_else(|| name.split_once(" the "))
            .unwrap()
            .0;
        for (prefix, type_line, subject, expected_trait) in [
            (
                "−2",
                "Planeswalker",
                short,
                Some(crate::AbilityTrait::ShortCardNameSelfReference),
            ),
            (
                "−2",
                "Planeswalker",
                name,
                Some(crate::AbilityTrait::CardNameSelfReference),
            ),
            ("−2", "Planeswalker", "This permanent", None),
            ("{T}", "Creature", "This creature", None),
        ] {
            let text = format!("{prefix}: {subject} deals 2 damage to any target.");
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012}", 0xf610 + index),
                "name": name, "layout": "normal", "mana_cost": "{0}",
                "type_line": type_line, "loyalty": "5", "power": "2", "toughness": "3",
                "oracle_text": text,
            });
            let original = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&original)).unwrap();
            let bytes =
                crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let ability = &loaded.catalog.abilities[0];
            let display = ability.display.as_ref().expect("attributed node text");
            let references: Vec<_> = display
                .tokens
                .iter()
                .filter_map(|token| {
                    use vizier_content_magic::RulesTextToken;
                    if matches!(token, RulesTextToken::CardName(_)) {
                        Some(crate::AbilityTrait::CardNameSelfReference)
                    } else if matches!(token, RulesTextToken::ShortCardName(_)) {
                        Some(crate::AbilityTrait::ShortCardNameSelfReference)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(
                references,
                expected_trait.into_iter().collect::<Vec<_>>(),
                "{text}"
            );
            let render = |catalog: &crate::DefinitionCatalog| {
                let report = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
                    .render_card(catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                report.plain_text(catalog).unwrap()
            };
            assert_eq!(render(&loaded.catalog), text);
        }
    }
}
