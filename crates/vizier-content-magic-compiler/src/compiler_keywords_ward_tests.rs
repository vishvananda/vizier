//! Costed ward in a keyword list uses the standalone ward trigger and payment.
use crate::{
    AbilityAst, EffectSpec, ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line,
    default_ruleset, normalize_oracle_for_comparison, ruleset_for_cards,
};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000fa81",
        "name": "Generic Flying Ward Subject", "layout": "normal",
        "type_line": "Creature", "power": "4", "toughness": "5",
        "oracle_text": text,
        "keywords": if text.to_ascii_lowercase().contains("flying") { vec!["Flying", "Ward"] } else { vec!["Ward"] },
    }).to_string()
}

pub(crate) fn keyword_lists_preserve_standalone_ward_costs_and_roundtrip() {
    ward_between_intrinsics_preserves_other_paragraphs();
    let base = default_ruleset().expect("ruleset");
    for cost in ["{1}", "{2}", "{3}", "{4}", "{W}{U}"] {
        let standalone =
            compile_json_line(&source(&format!("Ward {cost}")), &base).expect("standalone ward");
        for text in [
            format!("Flying, ward {cost}"),
            format!("Ward {cost}, flying"),
            format!("Flying, ward {cost}\nWhen this creature enters, scry 2."),
        ] {
            let compiled = compile_json_line(&source(&text), &base).expect("keyword list");
            let mut without_metadata: serde_json::Value =
                serde_json::from_str(&source(&text)).unwrap();
            without_metadata.as_object_mut().unwrap().remove("keywords");
            let inferred = compile_json_line(&without_metadata.to_string(), &base)
                .expect("printed keywords need no metadata");
            assert_eq!(inferred.card.keywords, compiled.card.keywords);
            assert_eq!(inferred.abilities[0].spec, compiled.abilities[0].spec);
            assert_eq!(inferred.abilities[0].program, compiled.abilities[0].program);
            assert!(
                compiled
                    .card
                    .keywords
                    .iter()
                    .any(|keyword| keyword == "Flying")
            );
            assert_eq!(compiled.abilities[0].spec, standalone.abilities[0].spec);
            assert_eq!(
                compiled.abilities[0].program,
                standalone.abilities[0].program
            );
            let AbilityAst::TriggeredEffects { effects, .. } = &compiled.abilities[0].ast else {
                panic!("ward is a targeting trigger");
            };
            assert_eq!(
                effects,
                &[EffectSpec::CounterTarget(crate::EffectRecipient::Target)]
            );
            let keywords = compiled.card.keywords.clone();
            let linked = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &linked).unwrap();
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let rendered = report.plain_text(&catalog).unwrap();
            assert_eq!(
                normalize_oracle_for_comparison(&rendered, &keywords),
                normalize_oracle_for_comparison(&text, &keywords),
            );
            let evidence =
                crate::draft_evidence(&[compile_json_line(&source(&text), &base).unwrap()])
                    .unwrap();
            let bytes = crate::compile_cardpack_artifact(&source(&text), &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            let loaded_report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id);
            assert_eq!(loaded_report.plain_text(&loaded.catalog).unwrap(), rendered);
        }
    }
}

fn ward_between_intrinsics_preserves_other_paragraphs() {
    for text in [
        "This spell can't be countered.\nTrample, ward {4}, haste\nToxic 4",
        "This spell can't be countered.\nWard {2}, flying\nToxic 1",
        "This spell can't be countered.\nFlying, ward {2}\nToxic 2",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000fa82",
            "name": "Generic Multiline Ward Subject", "layout": "normal",
            "type_line": "Creature", "power": "4", "toughness": "5",
            "oracle_text": text,
            "keywords": if text.contains("Trample") { vec!["Toxic", "Haste", "Trample", "Ward"] } else { vec!["Toxic", "Flying", "Ward"] },
        }).to_string();
        let base = default_ruleset().unwrap();
        let original = compile_json_line(&source, &base).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&original)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = &loaded.catalog;
        let face = &catalog.faces[0];
        let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
        let report = renderer.render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(catalog).unwrap(), text);
        let current = renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
        assert!(current.is_complete(), "{:?}", current.errors);
        assert_eq!(current.blocks, report.blocks);
    }
}

pub(crate) fn keyword_lists_refuse_missing_costs_and_nonkeyword_clauses() {
    let base = default_ruleset().unwrap();
    for text in [
        "Flying, ward",
        "Flying, ward {2} sometimes",
        "Flying, wardens {2}",
        "Flying, ward {2}, unknown",
        "Flying, this creature has ward {2}",
    ] {
        assert!(compile_json_line(&source(text), &base).is_err(), "{text}");
    }
}
