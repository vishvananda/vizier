pub(crate) fn source_bound_exile_compiles_renders_and_roundtrips() {
    let ruleset = crate::default_ruleset().unwrap();
    for target in [
        "nonland permanent an opponent controls",
        "creature",
        "artifact or creature",
        "artifact or creature an opponent controls",
        "artifact or enchantment you control",
        "artifact you control",
        "enchantment an opponent controls",
        "creature or enchantment an opponent controls",
        "creature or planeswalker an opponent controls",
        "artifact or creature you control",
    ] {
        let oracle = format!(
            "When this enchantment enters, exile target {target} until this enchantment leaves the battlefield."
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009201",
            "name": "Generic Temporary Prison", "layout": "normal",
            "mana_cost": "{W}", "type_line": "Enchantment", "oracle_text": oracle
        });
        let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compile");
        let targets = &card.abilities[0].spec.targets;
        if target.contains(" or ") {
            let (first, rest) = target.split_once(" or ").unwrap();
            let second = rest.split(' ').next().unwrap();
            let kind = |word: &str| match word {
                "artifact" => crate::PermanentType::Artifact,
                "creature" => crate::PermanentType::Creature,
                "enchantment" => crate::PermanentType::Enchantment,
                "planeswalker" => crate::PermanentType::Planeswalker,
                other => panic!("unexpected permanent type {other}"),
            };
            let types = vec![kind(first), kind(second)];
            if target.ends_with("you control") || target.ends_with("an opponent controls") {
                let crate::TargetSpecPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::Permanent,
                    predicate: vizier_rules::ObjectPredicate::All(parts),
                    inputs,
                } = &targets[0].predicate
                else {
                    panic!("expected controlled permanent types: {target}");
                };
                let mask = types.iter().fold(0, |mask, kind| mask | kind.runtime_bit());
                let controller = if target.ends_with("you control") {
                    vizier_rules::ObjectPredicate::ControlledBy(0)
                } else {
                    vizier_rules::ObjectPredicate::ControlledByOpponentOf(0)
                };
                assert_eq!(inputs, &[crate::TargetSpecPredicateInput::Controller]);
                assert_eq!(parts.len(), 2);
                assert!(parts.contains(&vizier_rules::ObjectPredicate::CardTypes(mask)));
                assert!(parts.contains(&controller));
            } else {
                assert_eq!(
                    targets[0].predicate,
                    crate::TargetSpecPredicate::PermanentTypes(types)
                );
            }
        }
        if target == "nonland permanent an opponent controls" {
            let crate::TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::All(parts),
                inputs,
            } = &targets[0].predicate
            else {
                panic!("expected nonland permanent controlled by an opponent");
            };
            assert_eq!(inputs, &[crate::TargetSpecPredicateInput::Controller]);
            assert_eq!(parts.len(), 2);
            assert!(parts.contains(&vizier_rules::ObjectPredicate::Not(Box::new(
                vizier_rules::ObjectPredicate::CardTypes(crate::PermanentType::Land.runtime_bit())
            ))));
            assert!(parts.contains(&vizier_rules::ObjectPredicate::ControlledByOpponentOf(0)));
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::AllowSyntheticOverlay,
        )
        .unwrap()
        .catalog;
        let report = vizier_content_magic::RulesTextRenderer::new(
            &catalog,
            vizier_content_magic::ReminderPolicy::None,
        )
        .render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), oracle);
    }
}
