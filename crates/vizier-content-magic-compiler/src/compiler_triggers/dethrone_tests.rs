use crate::*;

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000105",
        "name": "Generic Dethrone", "layout": "normal", "mana_cost": "{0}",
        "type_line": "Creature", "power": "3", "toughness": "4",
        "oracle_text": text, "keywords": if text.contains("Haste") { vec!["Dethrone", "Haste"] } else if text.contains("First strike") { vec!["Dethrone", "First strike"] } else { vec!["Dethrone"] }
    }).to_string()
}

fn dethrone_compiles_renders_and_roundtrips_its_complete_typed_contract() {
    let ruleset = default_ruleset().unwrap();
    for (text, count) in [
        ("Dethrone", 1),
        (
            "Dethrone (Whenever this creature attacks the player with the most life or tied for most life, put a +1/+1 counter on it.)",
            1,
        ),
        ("Dethrone\nDethrone", 2),
        ("Dethrone, dethrone", 2),
        ("Haste\nDethrone", 1),
        ("First strike, dethrone", 1),
    ] {
        let json = source(text);
        let compiled = compile_json_line(&json, &ruleset).unwrap();
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
        let evidence = draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = compile_cardpack_artifact(&json, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = &loaded.catalog;
        let dethrones: Vec<_> = catalog
            .abilities
            .iter()
            .filter(|ability| is_dethrone_keyword(catalog, ability))
            .collect();
        assert_eq!(dethrones.len(), count, "{text}");
        for ability in dethrones {
            assert!(ability.targets.is_empty());
            assert_eq!(
                ability.trigger.as_ref().unwrap().subject,
                TriggerSubject::SourceAttackingMostLifePlayer
            );
        }
        let rendered = RulesTextRenderer::new(catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let rendered = rendered.plain_text(catalog).unwrap();
        assert_eq!(rendered.matches("Dethrone").count(), count);
        assert!(
            rendered.contains(
                "this creature attacks the player with the most life or tied for most life"
            )
        );
    }
    for text in ["Dethroneship", "Dethrone 2", "Dethrone creatures"] {
        assert!(compile_json_line(&source(text), &ruleset).is_err());
    }
}

fn dethrone_decoder_refuses_changed_trigger_and_counter() {
    let ruleset = default_ruleset().unwrap();
    let card = compile_json_line(&source("Dethrone"), &ruleset).unwrap();
    let ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let mut catalog = build_catalog(vec![card], &ruleset).unwrap();
    let ability = catalog.abilities[0].clone();
    assert!(is_dethrone_keyword(&catalog, &ability));
    for subject in [
        TriggerSubject::Any,
        TriggerSubject::Source,
        TriggerSubject::SourceWithTwoOtherAttackers,
    ] {
        let mut mutant = ability.clone();
        mutant.trigger.as_mut().unwrap().subject = subject;
        assert!(!is_dethrone_keyword(&catalog, &mutant));
    }
    let mut mutant = ability.clone();
    mutant.trigger.as_mut().unwrap().observation_condition =
        Some(vizier_content_magic::TriggerObservationCondition::SourceSaddled);
    assert!(!is_dethrone_keyword(&catalog, &mutant));
    let program = ability.programs.resolution.unwrap();
    let index = usize::try_from(program.index()).unwrap();
    let vizier_rules::Operation::ConstInt { value, .. } =
        &mut catalog.programs[index].operations[0]
    else {
        panic!("counter amount");
    };
    *value = 2;
    assert!(!is_dethrone_keyword(&catalog, &ability));
}

pub(crate) fn assert_contract() {
    dethrone_compiles_renders_and_roundtrips_its_complete_typed_contract();
    dethrone_decoder_refuses_changed_trigger_and_counter();
}
