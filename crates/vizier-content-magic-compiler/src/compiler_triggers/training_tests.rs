use crate::*;

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000149",
        "name": "Generic Training", "layout": "normal", "mana_cost": "{0}",
        "type_line": "Creature", "power": "3", "toughness": "4",
        "oracle_text": text, "keywords": if text.contains("Haste") { vec!["Training", "Haste"] } else if text.contains("First strike") { vec!["Training", "First strike"] } else { vec!["Training"] }
    }).to_string()
}

fn training_compiles_renders_and_roundtrips_its_complete_typed_contract() {
    let ruleset = default_ruleset().unwrap();
    for (text, count) in [
        ("Training", 1),
        (
            "Training (Whenever this creature attacks with another creature with greater power, put a +1/+1 counter on this creature.)",
            1,
        ),
        ("Training\nTraining", 2),
        ("Training, training", 2),
        ("Haste\nTraining", 1),
        ("First strike, training", 1),
    ] {
        let json = source(text);
        let compiled = compile_json_line(&json, &ruleset).unwrap();
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
        let evidence = draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = compile_cardpack_artifact(&json, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = &loaded.catalog;
        let trainings: Vec<_> = catalog
            .abilities
            .iter()
            .filter(|ability| is_training_keyword(catalog, ability))
            .collect();
        assert_eq!(trainings.len(), count, "{text}");
        for ability in trainings {
            assert!(ability.targets.is_empty());
            assert_eq!(
                ability.trigger.as_ref().unwrap().subject,
                TriggerSubject::SourceWithGreaterPowerAttacker
            );
        }
        let rendered = RulesTextRenderer::new(catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let rendered = rendered.plain_text(catalog).unwrap();
        assert_eq!(rendered.matches("Training").count(), count);
        assert!(
            rendered.contains("this creature attacks with another creature with greater power")
        );
    }
    for text in ["Trainingship", "Training 2", "Training creatures"] {
        assert!(compile_json_line(&source(text), &ruleset).is_err());
    }
}

fn training_decoder_refuses_changed_trigger_and_counter() {
    let ruleset = default_ruleset().unwrap();
    let card = compile_json_line(&source("Training"), &ruleset).unwrap();
    let ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let mut catalog = build_catalog(vec![card], &ruleset).unwrap();
    let ability = catalog.abilities[0].clone();
    assert!(is_training_keyword(&catalog, &ability));
    for subject in [
        TriggerSubject::Any,
        TriggerSubject::Source,
        TriggerSubject::SourceWithTwoOtherAttackers,
    ] {
        let mut mutant = ability.clone();
        mutant.trigger.as_mut().unwrap().subject = subject;
        assert!(!is_training_keyword(&catalog, &mutant));
    }
    let mut mutant = ability.clone();
    mutant.trigger.as_mut().unwrap().observation_condition =
        Some(vizier_content_magic::TriggerObservationCondition::SourceSaddled);
    assert!(!is_training_keyword(&catalog, &mutant));
    let program = ability.programs.resolution.unwrap();
    let index = usize::try_from(program.index()).unwrap();
    let vizier_rules::Operation::ConstInt { value, .. } =
        &mut catalog.programs[index].operations[0]
    else {
        panic!("counter amount");
    };
    *value = 2;
    assert!(!is_training_keyword(&catalog, &ability));
}

fn token_training_uses_the_same_executable_keyword_and_roundtrips() {
    let ruleset = default_ruleset().unwrap();
    for body in ["training", "flying and training", "training and reach"] {
        let text =
            format!("Create a 1/1 green and white Human Soldier creature token with {body}.");
        let mut json: serde_json::Value = serde_json::from_str(&source(&text)).unwrap();
        json["type_line"] = "Sorcery".into();
        json["keywords"] = serde_json::json!([]);
        let json = json.to_string();
        let compiled = compile_json_line(&json, &ruleset).unwrap();
        let evidence = draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = compile_cardpack_artifact(&json, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        assert_eq!(
            loaded
                .catalog
                .abilities
                .iter()
                .filter(|ability| is_training_keyword(&loaded.catalog, ability))
                .count(),
            1
        );
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let expected = text.replace("training and reach", "reach and training");
        assert_eq!(rendered.plain_text(&loaded.catalog).unwrap(), expected);
    }
}

pub(crate) fn assert_contract() {
    training_compiles_renders_and_roundtrips_its_complete_typed_contract();
    training_decoder_refuses_changed_trigger_and_counter();
    token_training_uses_the_same_executable_keyword_and_roundtrips();
    super::super::spell_cast_token::tests::cast_token_envelope_uses_typed_spell_subjects_and_embedded_training();
}
