use super::*;
pub(crate) fn metadata_requires_a_fixed_embalm_cost() {
    let base = crate::default_ruleset().unwrap();
    for text in ["", "Embalm", "Embalm {X}", "Embalmed {W}"] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000eba3",
            "name": "Generic Embalm Near Miss", "layout": "normal", "type_line": "Creature — Cat",
            "power": "1", "toughness": "1", "oracle_text": text, "keywords": ["Embalm"],
        });
        assert!(
            crate::compile_json_line(&source.to_string(), &base).is_err(),
            "metadata must not provide {text:?}"
        );
    }
}
pub(crate) fn oracle_catalog_roundtrip_and_renderer_refuses_mutant() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000eba1","name":"Generic Embalmer","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Cat","oracle_text":"Embalm {W} ({W}, Exile this card from your graveyard: Create a token that's a copy of it, except it's a white Zombie Cat with no mana cost. Embalm only as a sorcery.)","power":"3","toughness":"2","keywords":["Embalm"]}"#;
    let base = crate::default_ruleset().unwrap();
    let card = crate::compile_json_line(source, &base).unwrap();
    let spec = &card.abilities[0].spec;
    let activation = spec.activation.as_ref().expect("Embalm activation");
    assert_eq!(activation.active_zones, Some(vec![AbilityZone::Graveyard]));
    assert_eq!(activation.timing, ActivationTiming::Sorcery);
    assert_eq!(
        activation.source_disposition,
        ActivationSourceDisposition::Exile
    );
    assert!(matches!(
        spec.effects.as_slice(),
        [EffectSpec::Primitive(EffectPrimitive::Copy {
            subject: EffectRecipient::Source,
            ..
        })]
    ));
    assert!(
        card.coverage.diagnostics.is_empty(),
        "{:?}",
        card.coverage.diagnostics
    );
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
    let artifact = crate::compile_cardpack_artifact(source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&artifact).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
    let mut catalog = loaded.catalog;
    for (policy, expected) in [
        (crate::ReminderPolicy::None, "Embalm {W}"),
        (
            crate::ReminderPolicy::Standard,
            "Embalm {W} ({W}, Exile this card from your graveyard: Create a token that's a copy of it, except it's a white Zombie Cat with no mana cost. Embalm only as a sorcery.)",
        ),
    ] {
        let report =
            crate::RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), expected);
    }
    catalog.abilities[0]
        .activation
        .as_mut()
        .unwrap()
        .source_disposition = ActivationSourceDisposition::None;
    assert!(
        !crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id)
            .is_complete()
    );
}
