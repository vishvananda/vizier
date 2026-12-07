use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer};

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f079",
        "name": "Generic Persist Subject", "layout": "normal", "mana_cost": "{2}",
        "type_line": "Creature — Human", "power": "3", "toughness": "3",
        "oracle_text": text, "keywords": keywords,
    })
    .to_string()
}

fn catalog(text: &str) -> crate::DefinitionCatalog {
    let base = crate::default_ruleset().unwrap();
    // The base's compound renderer uses source keyword metadata to order units.
    // The ordinary and reminder-text fixtures still omit persist metadata.
    let keywords = ["Flying", "Fear", "Persist"]
        .into_iter()
        .filter(|keyword| {
            text.to_ascii_lowercase()
                .contains(&keyword.to_ascii_lowercase())
        })
        .collect::<Vec<_>>();
    let card = crate::compile_json_line(&source(text, &keywords), &base).unwrap();
    assert_eq!(card.coverage.status, CoverageStatus::Parsed);
    let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap()
}

pub(crate) fn persist_compiles_from_oracle_and_composes_without_metadata() {
    for text in [
        "Persist",
        "Persist (When this creature dies, if it had no -1/-1 counters on it, return it to the battlefield under its owner's control with a -1/-1 counter on it.)",
        "Fear\nPersist",
        "Persist\nPersist",
    ] {
        let catalog = catalog(text);
        let abilities = catalog
            .abilities
            .iter()
            .filter(|ability| ability.trigger.is_some())
            .collect::<Vec<_>>();
        assert_eq!(
            abilities.len(),
            if text == "Persist\nPersist" { 2 } else { 1 }
        );
        for ability in abilities {
            let trigger = ability.trigger.as_ref().unwrap();
            assert_eq!(
                trigger.intervening_condition,
                Some(crate::TriggerConditionDefinition::SourceHasNoCounter {
                    counter: crate::CounterKind::MinusOneMinusOne
                })
            );
            assert_eq!(
                trigger.captures,
                [crate::TriggerCapture::ZoneChangeSuccessor]
            );
            assert_eq!(
                *catalog
                    .program(ability.programs.resolution.unwrap())
                    .unwrap(),
                vizier_content_magic::return_with_counter::program(
                    crate::CounterKind::MinusOneMinusOne,
                    1
                )
            );
        }
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&catalog).unwrap();
        let keywords = ["Persist".to_owned(), "Flying".to_owned(), "Fear".to_owned()];
        assert_eq!(
            crate::normalize_oracle_for_comparison(text, &keywords).unwrap(),
            crate::normalize_oracle_for_comparison(&rendered, &keywords).unwrap()
        );
    }
}

pub(crate) fn persist_artifact_roundtrip_preserves_condition_capture_and_counter() {
    for (text, keywords) in [
        ("Persist", vec!["Persist"]),
        ("Fear\nPersist", vec!["Fear", "Persist"]),
    ] {
        let source = source(text, &keywords);
        let card = crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let trigger = loaded
            .catalog
            .abilities
            .iter()
            .find_map(|ability| ability.trigger.as_ref())
            .unwrap();
        assert_eq!(
            trigger.intervening_condition,
            Some(crate::TriggerConditionDefinition::SourceHasNoCounter {
                counter: crate::CounterKind::MinusOneMinusOne
            })
        );
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::Standard)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete());
        let rendered = report.plain_text(&loaded.catalog).unwrap();
        let keywords = keywords.into_iter().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            crate::normalize_oracle_for_comparison(text, &keywords).unwrap(),
            crate::normalize_oracle_for_comparison(&rendered, &keywords).unwrap()
        );
    }
}

pub(crate) fn persist_rejects_near_miss_text_and_renderer_mutants() {
    for text in [
        "Persist 1",
        "Persistent",
        "Persist extra",
        "When this creature dies, return it to the battlefield.",
    ] {
        assert!(
            crate::compile_json_line(
                &source(text, &["Persist"]),
                &crate::default_ruleset().unwrap()
            )
            .is_err(),
            "{text}"
        );
    }
    for mutant in 0..4 {
        let mut catalog = catalog("Persist");
        match mutant {
            0 => {
                catalog.abilities[0]
                    .trigger
                    .as_mut()
                    .unwrap()
                    .intervening_condition = None;
            }
            1 => catalog.abilities[0]
                .trigger
                .as_mut()
                .unwrap()
                .captures
                .clear(),
            2 => {
                let program = catalog.abilities[0].programs.resolution.unwrap();
                catalog.programs[program.index() as usize] =
                    vizier_content_magic::return_with_counter::program(
                        crate::CounterKind::PlusOnePlusOne,
                        1,
                    );
            }
            3 => {
                let program = catalog.abilities[0].programs.resolution.unwrap();
                catalog.programs[program.index() as usize] =
                    vizier_content_magic::return_with_counter::program(
                        crate::CounterKind::MinusOneMinusOne,
                        2,
                    );
            }
            _ => unreachable!(),
        }
        assert!(
            !RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
                .render_card(catalog.cards[0].id)
                .is_complete()
        );
    }
}
