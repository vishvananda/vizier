use crate::*;

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000134",
        "name": "Generic Mentor", "layout": "normal", "mana_cost": "{0}",
        "type_line": "Creature", "power": "3", "toughness": "4",
        "oracle_text": text, "keywords": if text.contains("Haste") { vec!["Mentor", "Haste"] } else if text.contains("First strike") { vec!["Mentor", "First strike"] } else { vec!["Mentor"] }
    }).to_string()
}

pub(crate) fn mentor_compiles_renders_and_roundtrips_its_complete_typed_contract() {
    let ruleset = default_ruleset().unwrap();
    for (text, count) in [
        ("Mentor", 1),
        (
            "Mentor (Whenever this creature attacks, put a +1/+1 counter on target attacking creature with lesser power.)",
            1,
        ),
        ("Mentor\nMentor", 2),
        ("Haste\nMentor", 1),
    ] {
        let json = source(text);
        let compiled = compile_json_line(&json, &ruleset).unwrap();
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
        let evidence = draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = compile_cardpack_artifact(&json, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = &loaded.catalog;
        let mentors: Vec<_> = catalog
            .abilities
            .iter()
            .filter(|ability| is_mentor_keyword(catalog, ability))
            .collect();
        assert_eq!(mentors.len(), count, "{text}");
        for ability in mentors {
            assert_eq!(ability.targets.len(), 1);
            assert_eq!(
                ability.trigger.as_ref().unwrap().subject,
                TriggerSubject::Source
            );
        }
        let rendered = RulesTextRenderer::new(catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let rendered = rendered.plain_text(catalog).unwrap();
        assert_eq!(rendered.matches("Mentor").count(), count);
        assert!(rendered.contains("target attacking creature with lesser power"));
    }
    for text in ["Mentorship", "Mentor 2", "Mentor creatures"] {
        assert!(compile_json_line(&source(text), &ruleset).is_err());
    }
}

pub(crate) fn mentor_decoder_refuses_changed_trigger_target_or_effect() {
    let ruleset = default_ruleset().unwrap();
    let card = compile_json_line(&source("Mentor"), &ruleset).unwrap();
    let ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let mut catalog = build_catalog(vec![card], &ruleset).unwrap();
    let ability = catalog.abilities[0].clone();
    assert!(is_mentor_keyword(&catalog, &ability));
    let mut mutant = ability.clone();
    mutant.trigger.as_mut().unwrap().subject = TriggerSubject::Any;
    assert!(!is_mentor_keyword(&catalog, &mutant));
    for equal in [false, true] {
        let mut mutant = ability.clone();
        let TargetPredicate::PermanentCharacteristics {
            attacking,
            comparisons,
            ..
        } = &mut mutant.targets[0].predicate
        else {
            panic!("mentor target");
        };
        if equal {
            comparisons[0].comparison = TargetComparison::LessThanOrEqual;
        } else {
            *attacking = None;
        }
        assert!(!is_mentor_keyword(&catalog, &mutant));
    }
    let program = ability.programs.resolution.unwrap();
    let index = usize::try_from(program.index()).unwrap();
    let vizier_rules::Operation::ConstInt { value, .. } =
        &mut catalog.programs[index].operations[2]
    else {
        panic!("counter amount");
    };
    *value = 2;
    assert!(!is_mentor_keyword(&catalog, &ability));
}
