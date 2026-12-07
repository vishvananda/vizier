use crate::*;

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e121", "name": "Generic Melee Subject",
        "layout": "normal", "type_line": "Creature", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": ["Melee"]
    })
    .to_string()
}

pub(crate) fn melee_compiles_renders_and_round_trips_without_identity_dispatch() {
    let ruleset = default_ruleset().unwrap();
    for (text, instances) in [
        ("Melee", 1),
        (
            "Melee (Whenever this creature attacks, it gets +1/+1 until end of turn for each opponent you attacked this combat.)",
            1,
        ),
        ("Melee\nMelee", 2),
        (
            "Melee\nOther creatures you control have melee. (If a creature has multiple instances of melee, each triggers separately.)",
            2,
        ),
    ] {
        let source = source(text);
        let compiled = compile_json_line(&source, &ruleset).unwrap();
        let evidence = draft_evidence(&[compiled]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        assert_eq!(
            loaded
                .catalog
                .abilities
                .iter()
                .filter(|ability| vizier_content_magic::melee::is_keyword(&loaded.catalog, ability))
                .count(),
            instances
        );
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::Standard)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let text = rendered.plain_text(&loaded.catalog).unwrap();
        assert!(text.contains("Melee"), "{text}");
        assert!(text.contains("opponent you attacked this combat"), "{text}");
    }
}

pub(crate) fn melee_near_misses_and_decoder_mutants_are_refused() {
    let ruleset = default_ruleset().unwrap();
    for text in [
        "Meleeness",
        "Melee 2",
        "Other creatures you control have meleeness.",
    ] {
        assert!(compile_json_line(&source(text), &ruleset).is_err());
    }
    let compiled = compile_json_line(&source("Melee"), &ruleset).unwrap();
    let ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let mut catalog = build_catalog(vec![compiled], &ruleset).unwrap();
    let ability = catalog.abilities[0].clone();
    assert!(vizier_content_magic::melee::is_keyword(&catalog, &ability));
    let mut changed = ability.clone();
    changed.trigger.as_mut().unwrap().subject = TriggerSubject::Any;
    assert!(!vizier_content_magic::melee::is_keyword(&catalog, &changed));
    let resolution = ability.programs.resolution.unwrap();
    catalog.programs[resolution.index() as usize].operations[0] = vizier_rules::Operation::Return;
    assert!(!vizier_content_magic::melee::is_keyword(&catalog, &ability));
}
