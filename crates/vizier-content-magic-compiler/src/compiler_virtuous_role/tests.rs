pub(crate) fn virtuous_body_and_trigger_composition_round_trip() {
    for (name, reference) in [
        ("Generic Steward", "Generic Steward"),
        ("Generic Host", "this creature"),
    ] {
        let text = format!(
            "Whenever {reference} enters or attacks, create a Virtuous Role token attached to another target creature you control.\nWhenever an enchanted creature you control deals combat damage to a player, draw a card."
        );
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000fa01", "name":name,
            "layout":"normal", "type_line":"Creature — Human", "power":"3", "toughness":"4",
            "oracle_text":text, "keywords":["Role token"],
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap())
            .expect("generic role maker");
        assert!(compiled.abilities.iter().any(|ability| {
            ability.spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.subject == crate::TriggerSubject::ControlledEnchantedCreatureCombatDamage
            }) && ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::Draw,
                        ..
                    }
                )
            })
        }));
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let renderer = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None);
        let report = renderer.render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
        let token = &pack.catalog.tokens[0];
        let report = renderer.render_current(token.name, &token.abilities, &token.keywords, &[]);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            "Enchant creature\nEnchanted creature gets +1/+1 for each enchantment you control."
        );
    }
}

pub(crate) fn exact_exemplar_with_role_reminder_compiles() {
    let source = include_str!("../../../../fixtures/cards/foundation-virtuous-role.jsonl");
    crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
        .expect("canonical Oracle with Role reminder");
}
