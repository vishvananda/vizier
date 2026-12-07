use crate::{ReminderPolicy, RulesTextRenderer};

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000dd01",
        "name":"Generic Undying Subject", "layout":"normal", "type_line":"Creature",
        "power":"2", "toughness":"1", "oracle_text":text, "keywords":keywords})
    .to_string()
}

fn printed_forms_compile_render_and_artifact_roundtrip() {
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "Undying",
        "Haste\nUndying",
        "Undying\nUndying",
        "Undying (When this creature dies, if it had no +1/+1 counters on it, return it to the battlefield under its owner's control with a +1/+1 counter on it.)",
    ] {
        let keywords = if text.contains("Haste") {
            vec!["Haste", "Undying"]
        } else {
            vec!["Undying"]
        };
        let json = source(text, &keywords);
        let card = crate::compile_json_line(&json, &rules).unwrap();
        assert!(
            card.abilities
                .iter()
                .any(|ability| ability.mechanic_id == "keyword.undying")
        );
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&json, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = &loaded.catalog;
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let report = RulesTextRenderer::new(catalog, policy).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let rendered = report.plain_text(catalog).unwrap();
            assert!(rendered.contains("Undying"), "{rendered}");
        }
    }
    assert!(crate::compile_json_line(&source("Undying", &[]), &rules).is_ok());
}

fn near_misses_and_metadata_only_refuse() {
    let rules = crate::default_ruleset().unwrap();
    for text in ["Undying 2", "Not undying", "Undying extra", ""] {
        assert!(
            crate::compile_json_line(&source(text, &["Undying"]), &rules).is_err(),
            "{text}"
        );
    }
}

fn decoder_refuses_missing_condition_or_counter_mutant() {
    let rules = crate::default_ruleset().unwrap();
    let card = crate::compile_json_line(&source("Undying", &["Undying"]), &rules).unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let mut mutant = catalog.clone();
    mutant.abilities[0]
        .trigger
        .as_mut()
        .unwrap()
        .intervening_condition = None;
    assert!(
        !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
            .render_card(mutant.cards[0].id)
            .is_complete()
    );
    let mut mutant = catalog.clone();
    let id = mutant.abilities[0].programs.resolution.unwrap();
    let canonical = crate::return_with_counter::program(crate::CounterKind::PlusOnePlusOne, 2);
    mutant.programs[id.index() as usize] = canonical;
    assert_ne!(
        mutant.programs[id.index() as usize],
        catalog.programs[id.index() as usize]
    );
    assert!(
        !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
            .render_card(mutant.cards[0].id)
            .is_complete()
    );
}

pub(crate) fn assertions() {
    printed_forms_compile_render_and_artifact_roundtrip();
    near_misses_and_metadata_only_refuse();
    decoder_refuses_missing_condition_or_counter_mutant();
}
