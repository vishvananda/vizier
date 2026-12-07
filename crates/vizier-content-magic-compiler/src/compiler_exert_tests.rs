use crate::{AbilityAst, AdditionalCostSpec, ReminderPolicy, RulesTextRenderer, TriggerEventKind};

fn source(text: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000e701", "name":"Generic Exert Subject",
        "layout":"normal", "mana_cost":"{2}", "type_line":"Creature", "power":"3", "toughness":"3",
        "oracle_text":text, "keywords":["Exert"]}).to_string()
}

pub(crate) fn exert_variants_compile_render_and_round_trip_without_card_identity() {
    let ruleset = crate::default_ruleset().unwrap();
    let fixture = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/vertical-slice.vzc"
    ));
    let loaded = crate::load_cardpack(fixture)
        .expect("the regenerated fixture uses the current catalog layout");
    let upgraded = crate::encode_cardpack(&loaded).unwrap();
    assert_eq!(
        u16::from_le_bytes(upgraded[8..10].try_into().unwrap()),
        vizier_content_magic::CARDPACK_ARTIFACT_VERSION,
    );
    assert_eq!(
        crate::load_cardpack(&upgraded).unwrap().catalog,
        loaded.catalog
    );

    for text in [
        "You may exert this creature as it attacks. When you do, draw a card.",
        "You may exert this creature as it attacks. When you do, draw two cards.",
        "You may exert this creature as it attacks. When you do, it gets +2/+2 until end of turn.",
        "{1}, {T}: Untap target land.\n{1}, {T}, Exert this creature: Untap two target lands.",
        "{T}, Exert this creature: Create a 1/1 white Warrior creature token with vigilance.",
        "Exert this creature: Draw a card.",
    ] {
        let source = source(text);
        let compiled = crate::compile_json_line(&source, &ruleset).expect(text);
        if text.starts_with("You may") {
            assert_eq!(
                compiled.abilities[0].spec.trigger.as_ref().unwrap().event,
                TriggerEventKind::ExertedAsAttacker
            );
        } else {
            assert!(compiled.abilities.iter().any(|ability| matches!(&ability.ast,
                AbilityAst::ActivatedEffects { additional_costs, .. } if additional_costs == &[AdditionalCostSpec::Extension(crate::AdditionalCostExtension::ExertSource)])));
        }
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
    }
}

pub(crate) fn exert_does_not_accept_unrelated_permissions_or_extra_costs() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "You may exert this creature as it blocks. When you do, draw a card.",
        "You must exert this creature as it attacks. When you do, draw a card.",
        "{T}, Exert target creature: Draw a card.",
        "Exert this creature, Exert this creature: Draw a card.",
    ] {
        assert!(
            crate::compile_json_line(&source(text), &ruleset).is_err(),
            "{text}"
        );
    }
}
