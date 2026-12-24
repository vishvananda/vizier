use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

const SOURCE: &str = include_str!("../../../fixtures/cards/foundation-flip.jsonl");

pub(crate) fn flip_halves_compile_render_and_round_trip_with_shared_mana_and_color() {
    let rules = default_ruleset().unwrap();
    let cards = SOURCE
        .lines()
        .map(|line| compile_json_line(line, &rules).unwrap())
        .collect::<Vec<_>>();
    let linked = ruleset_for_cards(&rules, &cards).unwrap();
    let catalog = build_catalog(cards.clone(), &linked).unwrap();
    for card in &catalog.cards {
        assert_eq!(card.layout, crate::Layout::Flip);
        let front = catalog.face(card.faces[0]).unwrap();
        let flipped = catalog.face(card.faces[1]).unwrap();
        assert_eq!(
            catalog.cost(front.mana_cost),
            catalog.cost(flipped.mana_cost)
        );
        assert_eq!(front.colors, flipped.colors);
        assert_ne!(front.name, flipped.name);
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(card.id);
        assert!(report.is_complete(), "{:?}", report.errors);
    }
    let evidence = crate::draft_evidence(&cards).unwrap();
    let artifact = crate::compile_cardpack_artifact(SOURCE, &evidence).unwrap();
    let loaded = crate::load_cardpack(&artifact).unwrap();
    assert_eq!(loaded.catalog.canonical_hash(), catalog.canonical_hash());
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
    let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_face(loaded.catalog.cards[0].id, loaded.catalog.cards[0].faces[0]);
    assert_eq!(
        report.plain_text(&loaded.catalog).unwrap(),
        "When this creature has flying, flip it."
    );
}

// Check that the printed state trigger observes life without an intervening condition.
#[cfg(feature = "oracle-grammar")]
#[test]
fn life_threshold_flip_is_an_observation_not_an_intervening_if() {
    let source = serde_json::json!({
        "oracle_id": "710f1f8a-e5f7-4889-9f12-2611f42d5c73",
        "name": "Rune-Tail, Kitsune Ascendant // Rune-Tail's Essence",
        "layout": "flip",
        "card_faces": [
            {"name": "Rune-Tail, Kitsune Ascendant", "mana_cost": "{2}{W}",
             "type_line": "Legendary Creature — Fox Monk", "power": "2", "toughness": "2",
             "oracle_text": "When you have 30 or more life, flip Rune-Tail."},
            {"name": "Rune-Tail's Essence", "type_line": "Legendary Enchantment",
             "oracle_text": "Prevent all damage that would be dealt to creatures you control."}
        ]
    })
    .to_string();
    let source: crate::CardSource = serde_json::from_str(&source).unwrap();
    let rules = default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        crate::oracle_node::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::StateTrigger);
    assert!(trigger.intervening_condition.is_none());
    assert!(matches!(
        &trigger.observation_condition,
        Some(crate::TriggerObservationCondition::PermanentSet(crate::EffectCondition::Not(inner)))
            if matches!(inner.as_ref(), crate::EffectCondition::SourceControllerLifeAtMost(29))
    ));
    assert!(matches!(ability.program.operations.as_slice(), [
        vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::FlipObject, inputs, continuation_slot: None, item_bound: 1 },
        vizier_rules::Operation::Return,
    ] if inputs == &ability.program.parameters));
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(catalog.cards[0].faces.len(), 2);
}

#[test]
fn printed_rune_tail_compiles_both_faces_and_renders() {
    let source = serde_json::json!({
        "oracle_id": "710f1f8a-e5f7-4889-9f12-2611f42d5c73",
        "name": "Rune-Tail, Kitsune Ascendant // Rune-Tail's Essence",
        "layout": "flip",
        "card_faces": [
            {"name": "Rune-Tail, Kitsune Ascendant", "mana_cost": "{2}{W}",
             "type_line": "Legendary Creature — Fox Monk", "power": "2", "toughness": "2",
             "oracle_text": "When you have 30 or more life, flip Rune-Tail."},
            {"name": "Rune-Tail's Essence", "type_line": "Legendary Enchantment",
             "oracle_text": "Prevent all damage that would be dealt to creatures you control."}
        ]
    })
    .to_string();
    let rules = default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(&source, &rules).expect("both printed faces");
    assert!(card.abilities.iter().any(|ability| matches!(
        crate::decode_static_restriction(&ability.program),
        Ok(crate::StaticRestriction::DamageInterception {
            source: crate::StaticDamageSource::Any,
            recipient: crate::StaticDamageRecipient::ControllerCreatures,
            condition: crate::StaticDamageCondition::Always,
            outcome: crate::StaticDamageOutcome::Prevent,
        })
    )));
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &linked).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
}

#[cfg(feature = "oracle-grammar")]
#[test]
fn student_keyword_state_and_flipped_face_compile_as_typed_programs() {
    let source: crate::CardSource =
        include_str!("../../../fixtures/cards/flip-foundation-exemplar.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<crate::CardSource>(line).unwrap())
            .find(|source| source.name == "Student of Elements // Tobita, Master of Winds")
            .unwrap();
    let rules = default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let front = card
        .abilities
        .iter()
        .find(|ability| ability.face_index == 0)
        .unwrap();
    let trigger = front.spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.observation_condition,
        Some(crate::TriggerObservationCondition::SourceHasKeyword(
            crate::GrantedKeyword::Flying
        ))
    );
    assert!(trigger.intervening_condition.is_none());
    assert!(matches!(front.program.operations.as_slice(), [
        vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::FlipObject, inputs, continuation_slot: None, item_bound: 1 },
        vizier_rules::Operation::Return,
    ] if inputs == &front.program.parameters));
    let back = card
        .abilities
        .iter()
        .find(|ability| ability.face_index == 1)
        .unwrap();
    assert!(
        !vizier_content_magic::decode_static_operations(&back.program)
            .unwrap()
            .is_empty()
    );
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let faces = &catalog.cards[0].faces;
    assert_eq!(faces.len(), 2);
    assert_eq!(catalog.face(faces[0]).unwrap().abilities.len(), 1);
    assert_eq!(catalog.face(faces[1]).unwrap().abilities.len(), 1);
}
