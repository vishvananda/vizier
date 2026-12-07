use crate::{ReminderPolicy, RulesTextRenderer};

fn source(text: &str, creature: bool) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f044",
        "name": "Generic Sunburst Subject", "layout": "normal", "mana_cost": "{3}",
        "type_line": if creature { "Artifact Creature" } else { "Artifact" },
        "power": "1", "toughness": "1", "oracle_text": text,
        "keywords": if text.starts_with("Modular") { vec!["Modular", "Sunburst"] } else { vec!["Sunburst"] },
    }).to_string()
}

pub(crate) fn printed_variants_compile_render_and_roundtrip() {
    let base = crate::default_ruleset().unwrap();
    for (creature, text, rendered) in [
        (true, "Sunburst", "Sunburst"),
        (
            false,
            "Sunburst (This artifact enters with a charge counter on it for each color of mana spent to cast it.)",
            "Sunburst",
        ),
        (
            true,
            "Sunburst (This creature enters with a +1/+1 counter on it for each color of mana spent to cast it.)\nFlying",
            "Sunburst\nFlying",
        ),
        (
            true,
            "Modular—Sunburst (This creature enters with a +1/+1 counter on it for each color of mana spent to cast it. When it dies, you may put its +1/+1 counters on target artifact creature.)",
            "Modular—Sunburst",
        ),
        (false, "Modular—Sunburst", "Modular—Sunburst"),
    ] {
        let source = source(text, creature);
        let card = crate::compile_json_line(&source, &base).unwrap();
        if text.starts_with("Modular") {
            assert_eq!(
                vizier_content_magic::decode_static_operation(&card.abilities[0].program).unwrap(),
                vizier_content_magic::StaticOperation::EntersWithManaColorsCounters {
                    counter: crate::CounterKind::PlusOnePlusOne
                }
            );
        } else {
            assert_eq!(
                card.abilities[0].program,
                vizier_content_magic::sunburst::program()
            );
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let decoded = crate::load_cardpack(&bytes).unwrap();
        let report = RulesTextRenderer::new(&decoded.catalog, ReminderPolicy::None)
            .render_card(decoded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&decoded.catalog).unwrap(), rendered);
        assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
    }
}

pub(crate) fn malformed_and_metadata_only_sunburst_are_refused() {
    let base = crate::default_ruleset().unwrap();
    for text in [
        "",
        "Sunburst 2",
        "Sunburst extra",
        "Modular—Sunburst extra",
        "Modular—2",
        "Modular Sunburst",
    ] {
        assert!(
            crate::compile_json_line(&source(text, true), &base).is_err(),
            "{text}"
        );
    }
}
