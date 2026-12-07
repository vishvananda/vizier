use crate::{compile_oracle_fixture, compile_oracle_fixture_artifact, default_ruleset};
use vizier_rules::{Operation, QueryKind};

fn source(text: &str, metadata: &str) -> serde_json::Value {
    serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000155001",
        "name":"Generic Forward Chronicle", "layout":"saga", "type_line":"Enchantment — Saga",
        "mana_cost":"{2}{G}", "oracle_text":text, "keywords":[metadata],
    })
}

pub(crate) fn metadata_case_and_chapter_bounds_survive_artifact_and_text_roundtrips() {
    let base = default_ruleset().unwrap();
    for (metadata, layout) in [
        ("Read Ahead", "saga"),
        ("Read ahead", "saga"),
        ("Read Ahead", "normal"),
    ] {
        for (chapters, final_chapter, maximum) in [
            ("I — You gain 1 life.\nII, III — You gain 2 life.", "III", 3),
            (
                "I, II — Draw a card.\nIII — You gain 3 life.\nIV — You gain 4 life.",
                "IV",
                4,
            ),
        ] {
            let text = format!(
                "Read ahead (Choose a chapter and start with that many lore counters. Add one after your draw step. Skipped chapters don't trigger. Sacrifice after {final_chapter}.)\n{chapters}"
            );
            let mut input = source(&text, metadata);
            input["layout"] = layout.into();
            let compiled = compile_oracle_fixture(&input.to_string(), &base).unwrap();
            let choice = crate::decode_entry_stored_integer(&compiled.abilities[0].program)
                .unwrap()
                .unwrap();
            assert_eq!(choice.slot, vizier_content_magic::read_ahead::CHAPTER_SLOT);
            assert_eq!((choice.minimum, choice.maximum), (1, maximum));
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = compile_oracle_fixture_artifact(&input.to_string(), &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let rendered = report.plain_text(&loaded.catalog).unwrap();
            assert_eq!(rendered, format!("Read ahead\n{chapters}"));
        }
    }
    for text in [
        "Read ahead",
        "Read ahead\nIIII — You gain 1 life.",
        "Read ahead extra\nI — You gain 1 life.",
    ] {
        assert!(
            compile_oracle_fixture(&source(text, "Read Ahead").to_string(), &base).is_err(),
            "{text}"
        );
    }
}

pub(crate) fn domain_chapter_captures_the_controllers_count_and_roundtrips() {
    let text = "Read ahead\nI — You gain 1 life.\nII — Create a 1/1 green Saproling creature token.\nIII — Domain — Target creature you control gets +X/+X and gains trample until end of turn, where X is the number of basic land types among lands you control.";
    let input = source(text, "Read Ahead");
    let base = default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(&input.to_string(), &base).unwrap();
    let chapter = compiled.abilities.last().unwrap();
    assert!(chapter.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::ControlledBasicLandTypeCount,
            ..
        }
    )));
    assert_eq!(
        chapter.program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    assert_eq!(chapter.continuous_programs.len(), 2);
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&input.to_string(), &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let rendered = report.plain_text(&loaded.catalog).unwrap();
    assert_eq!(
        crate::normalize_oracle_for_comparison(text, &[]).unwrap(),
        crate::normalize_oracle_for_comparison(&rendered, &[]).unwrap()
    );
}
