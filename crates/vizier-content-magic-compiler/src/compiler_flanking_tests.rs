use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009425",
        "name": "Generic Flanking Subject", "layout": "normal",
        "type_line": "Creature — Knight", "power": "2", "toughness": "4",
        "oracle_text": text, "keywords": keywords,
    })
    .to_string()
}

pub(crate) fn printed_forms_lower_render_and_roundtrip() {
    let base = default_ruleset().unwrap();
    for (text, keywords, expected, count) in [
        ("Flanking".to_owned(), vec!["Flanking"], "Flanking", 1),
        (
            format!("Flanking ({})", vizier_content_magic::flanking::REMINDER),
            vec!["Flanking"],
            "Flanking",
            1,
        ),
        (
            "Haste\nFlanking".to_owned(),
            vec!["Flanking", "Haste"],
            "Haste\nFlanking",
            1,
        ),
        (
            "Flying, flanking".to_owned(),
            vec!["Flying", "Flanking"],
            // Node lowering renders the line as it is printed.
            "Flying, flanking",
            1,
        ),
        (
            "Flanking\nFlanking".to_owned(),
            vec!["Flanking"],
            "Flanking\nFlanking",
            2,
        ),
        ("Flanking".to_owned(), vec![], "Flanking", 1),
    ] {
        let text_source = source(&text, &keywords);
        let card = compile_json_line(&text_source, &base).unwrap();
        assert_eq!(card.abilities.len(), count);
        assert_eq!(card.coverage.status, crate::CoverageStatus::Parsed);
        for ability in &card.abilities {
            let trigger = ability.spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.event, crate::TriggerEventKind::CreatureBlocks);
            assert_eq!(trigger.subject, crate::TriggerSubject::CombatAttacker);
            assert!(trigger.intervening_condition.is_none());
            assert!(ability.spec.targets.is_empty());
            assert_eq!(
                ability.program,
                vizier_content_magic::flanking::combat_subject_pump_program(-1, -1)
            );
        }
        let linked = ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card.clone()], &linked).unwrap();
        assert!(
            catalog
                .abilities
                .iter()
                .all(|ability| vizier_content_magic::flanking::is_flanking(&catalog, ability))
        );
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), expected);
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&text_source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        assert!(loaded.catalog.abilities.iter().all(|ability| {
            vizier_content_magic::flanking::is_flanking(&loaded.catalog, ability)
        }));
    }
    assert_eq!(crate::GrantedKeyword::Flanking.runtime_tag(), 27);
    assert_eq!(
        crate::GrantedKeyword::from_runtime_tag(27),
        Some(crate::GrantedKeyword::Flanking)
    );
    assert_eq!(
        crate::GrantedKeyword::from_runtime_tag(24),
        Some(crate::GrantedKeyword::Infect)
    );
}

pub(crate) fn near_misses_and_unprinted_metadata_reject() {
    let base = default_ruleset().unwrap();
    for text in ["Flank", "Flanking 2", "Flanking creatures get +1/+1.", ""] {
        assert!(
            compile_json_line(&source(text, &["Flanking"]), &base).is_err(),
            "{text}"
        );
    }
}

pub(crate) fn decoder_rejects_altered_trigger_and_effect() {
    let base = default_ruleset().unwrap();
    let card = compile_json_line(&source("Flanking", &["Flanking"]), &base).unwrap();
    let linked = ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &linked).unwrap();
    let ability = &catalog.abilities[0];
    let mut mutant = ability.clone();
    mutant.trigger.as_mut().unwrap().subject = crate::TriggerSubject::CombatBlocker;
    assert!(!vizier_content_magic::flanking::is_flanking(
        &catalog, &mutant
    ));
    mutant = ability.clone();
    mutant.trigger.as_mut().unwrap().object_filter = None;
    assert!(!vizier_content_magic::flanking::is_flanking(
        &catalog, &mutant
    ));
    mutant = ability.clone();
    mutant.captures.clear();
    assert!(!vizier_content_magic::flanking::is_flanking(
        &catalog, &mutant
    ));
    let mut altered = catalog.clone();
    let resolution = ability.programs.resolution.unwrap();
    let index = altered
        .programs
        .iter()
        .position(|program| Some(program) == catalog.program(resolution))
        .unwrap();
    altered.programs[index] = vizier_content_magic::flanking::combat_subject_pump_program(-2, -1);
    assert!(!vizier_content_magic::flanking::is_flanking(
        &altered, ability
    ));
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(catalog.cards[0].id);
    assert!(report.is_complete());
    // A node-lowered ability renders its printed text, which drops the
    // reminder.
    assert_eq!(report.plain_text(&catalog).unwrap(), "Flanking");
}
