use crate::{AbilityAst, ReminderPolicy, RulesTextRenderer, default_ruleset};

pub(crate) fn sorcerer_body_grants_attack_scry_and_round_trips() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009878",
        "name": "Generic Sorcerer Maker", "layout": "normal", "type_line": "Sorcery",
        "oracle_text": "Create a Sorcerer Role token attached to target creature you control."
    })
    .to_string();
    let compiled = crate::compile_oracle_fixture(&source, &default_ruleset().unwrap()).unwrap();
    let body = &compiled.tokens[0].spec;
    assert_eq!(body.name, "Sorcerer");
    assert_eq!(body.abilities.len(), 3);
    let AbilityAst::StaticGrantAbility { granted, .. } = &body.abilities[2] else {
        panic!("Sorcerer grants an ability to its enchanted creature");
    };
    let AbilityAst::TriggeredEffects { trigger, .. } = &**granted else {
        panic!("granted attack trigger");
    };
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
    let token = &pack.catalog.tokens[0];
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None).render_current(
        token.name,
        &token.abilities,
        &token.keywords,
        &[],
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let rendered = report.plain_text(&pack.catalog).unwrap();
    assert!(rendered.contains("+1/+1"), "{rendered}");
    assert!(
        rendered.contains("Whenever this creature attacks, scry 1."),
        "{rendered}"
    );
}

pub(crate) fn sorcerer_creation_envelopes_compile_render_and_round_trip() {
    for text in [
        "When this creature enters, you may pay {2}. If you do, create a Sorcerer Role token attached to it.",
        "Whenever you cast an instant or sorcery spell, create a Sorcerer Role token attached to up to one other target creature you control.",
        "{1}, Sacrifice this creature: Draw a card. Create a Sorcerer Role token attached to up to one other target creature you control. Activate only as a sorcery.",
    ] {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000009879",
            "name":"Generic Sorcerer Host", "layout":"normal", "type_line":"Creature",
            "power":"2", "toughness":"4", "oracle_text":text
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &default_ruleset().unwrap()).expect(text);
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
    }
}

pub(crate) fn sorcerer_shared_token_across_creation_envelopes() {
    let texts = [
        "When this creature enters, you may pay {2}. If you do, create a Sorcerer Role token attached to it.",
        "Whenever you cast an instant or sorcery spell, create a Sorcerer Role token attached to up to one other target creature you control.",
        "{1}, Sacrifice this creature: Draw a card. Create a Sorcerer Role token attached to up to one other target creature you control. Activate only as a sorcery.",
    ];
    let source = texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            serde_json::json!({
        "oracle_id":format!("00000000-0000-4000-8000-{:012}",99000+i),
        "name":format!("Generic Sorcerer Maker {i}"), "layout":"normal", "type_line":"Creature",
        "power":"2", "toughness":"3", "oracle_text":text
    }).to_string()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let cards = source
        .lines()
        .map(|line| crate::compile_oracle_fixture(line, &default_ruleset().unwrap()).unwrap())
        .collect::<Vec<_>>();
    let evidence = crate::draft_evidence(&cards).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
    crate::validate_rules_text_coverage(&pack.catalog).unwrap();
}

pub(crate) fn optional_role_targets_use_canonical_predicates() {
    for subject in [
        "target creature",
        "target creature you control",
        "other target creature you control",
    ] {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000009882", "name":"Generic Optional Role Maker",
            "layout":"normal", "type_line":"Sorcery",
            "oracle_text":format!("Create a Sorcerer Role token attached to up to one {subject}.")
        }).to_string();
        let card = crate::compile_oracle_fixture(&source, &default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        crate::validate_rules_text_coverage(&pack.catalog).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
    }
}

pub(crate) fn mana_reflexive_round_trip_retains_separate_targeted_companion() {
    let source = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000009880", "name":"Generic Combat Role Maker",
        "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"2",
        "oracle_text":"At the beginning of combat on your turn, you may pay {1}. When you do, create a Sorcerer Role token attached to target creature you control."
    }).to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().unwrap()).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let mut pack = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
    let face = &pack.catalog.faces[0];
    let parent = pack.catalog.ability(face.abilities[0]).unwrap();
    assert!(parent.targets.is_empty());
    let crate::ResolutionPaymentCost::FixedReflexive {
        reflexive_ordinal, ..
    } = parent.resolution_payment.as_ref().unwrap().cost
    else {
        panic!("reflexive payment");
    };
    let companion = pack
        .catalog
        .ability_on_owner(parent.owner, reflexive_ordinal)
        .unwrap();
    assert!(!face.abilities.contains(&companion));
    assert_eq!(pack.catalog.ability(companion).unwrap().targets.len(), 1);
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(
        report
            .plain_text(&pack.catalog)
            .unwrap()
            .contains(". When you do, create")
    );
    let parent_id = parent.id;
    if let crate::ResolutionPaymentCost::FixedReflexive {
        reflexive_ordinal, ..
    } = &mut pack.catalog.abilities[parent_id.index() as usize]
        .resolution_payment
        .as_mut()
        .unwrap()
        .cost
    {
        *reflexive_ordinal = 12345;
    }
    assert!(crate::encode_cardpack(&pack).is_err());
}
